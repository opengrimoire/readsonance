//! A small tree for XML and HTML documents.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};

use html5ever::tendril::{StrTendril, TendrilSink};
use html5ever::tree_builder::{
    ElemName, ElementFlags, NodeOrText, QuirksMode, TreeBuilderOpts, TreeSink,
};
use html5ever::{LocalName, ParseOpts, QualName, parse_document};
use quick_xml::NsReader;
use quick_xml::XmlVersion;
use quick_xml::escape::{resolve_html5_entity, resolve_xml_entity};
use quick_xml::events::{BytesStart, Event};
use quick_xml::name::ResolveResult;

use crate::archive::limit;
use crate::error::{BookError, LimitKind};
use crate::limits::Limits;

const HTML_NAMESPACE: &str = "http://www.w3.org/1999/xhtml";
const SVG_NAMESPACE: &str = "http://www.w3.org/2000/svg";
const MATHML_NAMESPACE: &str = "http://www.w3.org/1998/Math/MathML";

/// Document types that make a browser accept HTML entities, such as `&nbsp;`, in XML.
const XHTML_PUBLIC_IDS: [&str; 7] = [
    "-//W3C//DTD XHTML 1.0 Transitional//EN",
    "-//W3C//DTD XHTML 1.1//EN",
    "-//W3C//DTD XHTML 1.0 Strict//EN",
    "-//W3C//DTD XHTML 1.0 Frameset//EN",
    "-//W3C//DTD XHTML Basic 1.0//EN",
    "-//W3C//DTD XHTML 1.1 plus MathML 2.0//EN",
    "-//W3C//DTD XHTML 1.1 plus MathML 2.0 plus SVG 1.1//EN",
];

/// Index of a node in its document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(u32);

/// The vocabulary of an element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Namespace {
    /// HTML.
    Html,
    /// Vector images.
    Svg,
    /// Formulas.
    MathMl,
    /// Any other one, such as the package files of an EPUB.
    Other,
}

impl Namespace {
    fn from_uri(uri: &str) -> Self {
        match uri {
            HTML_NAMESPACE => Self::Html,
            SVG_NAMESPACE => Self::Svg,
            MATHML_NAMESPACE => Self::MathMl,
            _ => Self::Other,
        }
    }
}

/// One attribute, with the name as it is written, such as `epub:type`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attribute {
    /// Name with its prefix.
    pub name: String,
    /// Value without entities.
    pub value: String,
}

/// The content of a node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeData {
    /// The root.
    Root,
    /// An element.
    Element {
        /// Its vocabulary.
        namespace: Namespace,
        /// Its name without a prefix.
        name: String,
        /// Its attributes, in order.
        attributes: Vec<Attribute>,
    },
    /// Text without entities.
    Text(String),
}

/// A node with its place in the tree.
#[derive(Clone, Debug)]
pub struct Node {
    /// What it is.
    pub data: NodeData,
    parent: Option<NodeId>,
    children: Vec<NodeId>,
}

/// A parsed document. Comments and processing instructions are left out.
#[derive(Clone, Debug)]
pub struct Document {
    nodes: Vec<Node>,
}

/// One step of a walk through the tree, in document order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Enter(NodeId),
    Leave(NodeId),
}

impl Document {
    /// The root, which contains the top element.
    pub const ROOT: NodeId = NodeId(0);

    fn new() -> Self {
        Self {
            nodes: vec![Node {
                data: NodeData::Root,
                parent: None,
                children: Vec::new(),
            }],
        }
    }

    /// Parses a section of a book in the same way as a browser: as XML, and as HTML when it is not
    /// valid XML or does not use the namespace of XHTML.
    ///
    /// # Errors
    ///
    /// Fails only when the document breaks a limit.
    pub fn parse_section(text: &str, file: &str, limits: &Limits) -> Result<Self, BookError> {
        match Self::parse_xml_inner(text, file, limits) {
            Ok(document) if document.top_namespace() == Some(Namespace::Html) => Ok(document),
            Ok(_) | Err(XmlFailure::Invalid) => Self::parse_html(text, file, limits),
            Err(XmlFailure::Limit(error)) => Err(error),
        }
    }

    /// Parses a file that must be XML, such as the package of an EPUB.
    ///
    /// # Errors
    ///
    /// Fails when the text is not valid XML or breaks a limit.
    pub fn parse_xml(text: &str, file: &str, limits: &Limits) -> Result<Self, BookError> {
        Self::parse_xml_inner(text, file, limits).map_err(|failure| match failure {
            XmlFailure::Invalid => BookError::Structure("a file of the package is not valid XML"),
            XmlFailure::Limit(error) => error,
        })
    }

    fn parse_xml_inner(text: &str, file: &str, limits: &Limits) -> Result<Self, XmlFailure> {
        let mut reader = NsReader::from_str(text);
        reader.config_mut().expand_empty_elements = true;
        let mut document = Self::new();
        let mut open = vec![Self::ROOT];
        let mut html_entities = false;
        loop {
            let (namespace, event) = reader
                .read_resolved_event()
                .map_err(|_| XmlFailure::Invalid)?;
            let parent = *open.last().ok_or(XmlFailure::Invalid)?;
            match event {
                Event::Start(start) => {
                    let namespace = match namespace {
                        ResolveResult::Bound(uri) => Namespace::from_uri(uri.0),
                        ResolveResult::Unbound => Namespace::Other,
                        ResolveResult::Unknown(_) => return Err(XmlFailure::Invalid),
                    };
                    if parent == Self::ROOT && !document.children(parent).is_empty() {
                        return Err(XmlFailure::Invalid);
                    }
                    let attributes = read_attributes(&reader, &start, html_entities)?;
                    let name = start.local_name().as_ref().to_owned();
                    let id = document.push(NodeData::Element {
                        namespace,
                        name,
                        attributes,
                    });
                    document.attach(parent, id);
                    open.push(id);
                    if open.len() > limits.depth {
                        return Err(XmlFailure::Limit(limit(LimitKind::Depth, file)));
                    }
                }
                Event::End(_) => {
                    open.pop();
                }
                Event::Text(text) => {
                    let text = text.xml10_content();
                    if parent == Self::ROOT {
                        if !text.trim().is_empty() {
                            return Err(XmlFailure::Invalid);
                        }
                    } else if text.contains("]]>") {
                        return Err(XmlFailure::Invalid);
                    } else {
                        document.append_text(parent, &text);
                    }
                }
                Event::CData(text) => {
                    if parent == Self::ROOT {
                        return Err(XmlFailure::Invalid);
                    }
                    document.append_text(parent, &text.xml10_content());
                }
                Event::GeneralRef(reference) => {
                    if parent == Self::ROOT {
                        return Err(XmlFailure::Invalid);
                    }
                    let character = reference
                        .resolve_char_ref()
                        .map_err(|_| XmlFailure::Invalid)?;
                    if let Some(character) = character {
                        document.append_text(parent, character.encode_utf8(&mut [0; 4]));
                    } else {
                        let name = reference.xml10_content();
                        let text =
                            resolve_entity(&name, html_entities).ok_or(XmlFailure::Invalid)?;
                        document.append_text(parent, text);
                    }
                }
                Event::DocType(doctype) => {
                    let text = doctype.xml10_content();
                    html_entities = XHTML_PUBLIC_IDS.iter().any(|id| text.contains(id));
                }
                Event::Eof => break,
                Event::Empty(_) | Event::Comment(_) | Event::PI(_) | Event::Decl(_) => {}
            }
            if document.nodes.len() > limits.nodes {
                return Err(XmlFailure::Limit(limit(LimitKind::Nodes, file)));
            }
        }
        if open.len() != 1 || document.children(Self::ROOT).is_empty() {
            return Err(XmlFailure::Invalid);
        }
        Ok(document)
    }

    /// Parses HTML, which never fails for wrong markup.
    ///
    /// # Errors
    ///
    /// Fails only when the document breaks a limit.
    pub fn parse_html(text: &str, file: &str, limits: &Limits) -> Result<Self, BookError> {
        let sink = HtmlSink {
            document: RefCell::new(Self::new()),
            max_nodes: limits.nodes,
            is_full: Cell::new(false),
        };
        let options = ParseOpts {
            tree_builder: TreeBuilderOpts {
                scripting_enabled: false,
                ..TreeBuilderOpts::default()
            },
            ..ParseOpts::default()
        };
        let mut parser = parse_document(sink, options);
        // Small pieces let a document that is too large stop early.
        let mut rest = text;
        while !rest.is_empty() {
            let mut end = rest.len().min(HTML_PIECE_BYTES);
            while !rest.is_char_boundary(end) {
                end += 1;
            }
            let (piece, after) = rest.split_at(end);
            parser.process(StrTendril::from_slice(piece));
            if parser.tokenizer.sink.sink.is_full.get() {
                return Err(limit(LimitKind::Nodes, file));
            }
            rest = after;
        }
        let document = parser.finish();
        if document.max_depth() > limits.depth {
            return Err(limit(LimitKind::Depth, file));
        }
        Ok(document)
    }

    fn top_namespace(&self) -> Option<Namespace> {
        self.children(Self::ROOT)
            .iter()
            .find_map(|id| match self.data(*id) {
                NodeData::Element { namespace, .. } => Some(*namespace),
                _ => None,
            })
    }

    fn max_depth(&self) -> usize {
        let mut depth: usize = 0;
        let mut max: usize = 0;
        for step in self.walk(Self::ROOT) {
            match step {
                Step::Enter(_) => {
                    depth += 1;
                    max = max.max(depth);
                }
                Step::Leave(_) => depth -= 1,
            }
        }
        max
    }

    /// The content of a node.
    pub fn data(&self, id: NodeId) -> &NodeData {
        &self.nodes[id.0 as usize].data
    }

    /// The nodes directly inside a node.
    pub fn children(&self, id: NodeId) -> &[NodeId] {
        &self.nodes[id.0 as usize].children
    }

    /// The name of an element, or nothing for other nodes.
    pub fn name(&self, id: NodeId) -> Option<&str> {
        match self.data(id) {
            NodeData::Element { name, .. } => Some(name),
            _ => None,
        }
    }

    /// The value of an attribute.
    pub fn attribute(&self, id: NodeId, wanted: &str) -> Option<&str> {
        match self.data(id) {
            NodeData::Element { attributes, .. } => attributes
                .iter()
                .find(|attribute| attribute.name == wanted)
                .map(|attribute| attribute.value.as_str()),
            _ => None,
        }
    }

    /// The first element with a name, in document order.
    pub fn find(&self, from: NodeId, wanted: &str) -> Option<NodeId> {
        self.elements(from)
            .find(|id| self.name(*id) == Some(wanted))
    }

    /// Every element inside a node, itself included, in document order.
    pub fn elements(&self, from: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        self.walk(from).filter_map(|step| match step {
            Step::Enter(id) if self.name(id).is_some() => Some(id),
            _ => None,
        })
    }

    /// All text inside a node.
    pub fn text(&self, from: NodeId) -> String {
        self.walk(from)
            .filter_map(|step| match step {
                Step::Enter(id) => match self.data(id) {
                    NodeData::Text(text) => Some(text.as_str()),
                    _ => None,
                },
                Step::Leave(_) => None,
            })
            .collect()
    }

    /// Walks a part of the tree without recursion.
    pub(crate) fn walk(&self, from: NodeId) -> impl Iterator<Item = Step> + '_ {
        let mut stack = vec![Step::Enter(from)];
        std::iter::from_fn(move || {
            let step = stack.pop()?;
            if let Step::Enter(id) = step {
                stack.push(Step::Leave(id));
                stack.extend(
                    self.children(id)
                        .iter()
                        .rev()
                        .map(|child| Step::Enter(*child)),
                );
            }
            Some(step)
        })
    }

    fn push(&mut self, data: NodeData) -> NodeId {
        // The node limit keeps the length far below the maximum of the index.
        let id = NodeId(u32::try_from(self.nodes.len()).unwrap_or(u32::MAX));
        self.nodes.push(Node {
            data,
            parent: None,
            children: Vec::new(),
        });
        id
    }

    fn attach(&mut self, parent: NodeId, child: NodeId) {
        self.nodes[child.0 as usize].parent = Some(parent);
        self.nodes[parent.0 as usize].children.push(child);
    }

    fn append_text(&mut self, parent: NodeId, text: &str) {
        let last = self.children(parent).last().copied();
        if let Some(last) = last
            && let NodeData::Text(existing) = &mut self.nodes[last.0 as usize].data
        {
            existing.push_str(text);
            return;
        }
        let id = self.push(NodeData::Text(text.to_owned()));
        self.attach(parent, id);
    }

    fn detach(&mut self, id: NodeId) {
        if let Some(parent) = self.nodes[id.0 as usize].parent.take() {
            self.nodes[parent.0 as usize]
                .children
                .retain(|child| *child != id);
        }
    }

    fn insert_before(&mut self, sibling: NodeId, new: NodeId) {
        let Some(parent) = self.nodes[sibling.0 as usize].parent else {
            return;
        };
        self.detach(new);
        let siblings = &mut self.nodes[parent.0 as usize].children;
        let index = siblings
            .iter()
            .position(|child| *child == sibling)
            .unwrap_or(siblings.len());
        siblings.insert(index, new);
        self.nodes[new.0 as usize].parent = Some(parent);
    }
}

const HTML_PIECE_BYTES: usize = 64 * 1024;

enum XmlFailure {
    Invalid,
    Limit(BookError),
}

fn resolve_entity(name: &str, html_entities: bool) -> Option<&'static str> {
    resolve_xml_entity(name).or_else(|| html_entities.then(|| resolve_html5_entity(name)).flatten())
}

fn read_attributes(
    reader: &NsReader<&[u8]>,
    start: &BytesStart<'_>,
    html_entities: bool,
) -> Result<Vec<Attribute>, XmlFailure> {
    let mut attributes = Vec::new();
    for attribute in start.attributes() {
        let attribute = attribute.map_err(|_| XmlFailure::Invalid)?;
        if attribute.key.prefix().is_some()
            && let (ResolveResult::Unknown(_), _) =
                reader.resolver().resolve_attribute(attribute.key)
        {
            return Err(XmlFailure::Invalid);
        }
        if attribute.value.contains('<') {
            return Err(XmlFailure::Invalid);
        }
        let value = attribute
            .normalized_value_with(XmlVersion::Explicit1_0, 1, |name| {
                resolve_entity(name, html_entities)
            })
            .map_err(|_| XmlFailure::Invalid)?;
        attributes.push(Attribute {
            name: attribute.key.as_ref().to_owned(),
            value: value.into_owned(),
        });
    }
    Ok(attributes)
}

struct HtmlSink {
    document: RefCell<Document>,
    max_nodes: usize,
    is_full: Cell<bool>,
}

/// The name of an element, copied out of the tree because the parser holds it while it changes the
/// tree.
#[derive(Debug)]
struct SinkName(QualName);

impl ElemName for SinkName {
    fn ns(&self) -> &html5ever::Namespace {
        &self.0.ns
    }

    fn local_name(&self) -> &LocalName {
        &self.0.local
    }
}

impl HtmlSink {
    fn push(&self, data: NodeData) -> NodeId {
        let mut document = self.document.borrow_mut();
        if document.nodes.len() > self.max_nodes {
            self.is_full.set(true);
        }
        document.push(data)
    }
}

impl TreeSink for HtmlSink {
    type Handle = NodeId;
    type Output = Document;
    type ElemName<'a> = SinkName;

    fn finish(self) -> Document {
        self.document.into_inner()
    }

    fn parse_error(&self, _message: Cow<'static, str>) {}

    fn get_document(&self) -> NodeId {
        Document::ROOT
    }

    fn elem_name<'a>(&'a self, target: &'a NodeId) -> SinkName {
        let document = self.document.borrow();
        let (uri, name) = match document.data(*target) {
            NodeData::Element {
                namespace, name, ..
            } => (
                match namespace {
                    Namespace::Html => HTML_NAMESPACE,
                    Namespace::Svg => SVG_NAMESPACE,
                    Namespace::MathMl => MATHML_NAMESPACE,
                    Namespace::Other => "",
                },
                name.as_str(),
            ),
            NodeData::Root | NodeData::Text(_) => ("", ""),
        };
        SinkName(QualName::new(None, uri.into(), name.into()))
    }

    fn create_element(
        &self,
        name: QualName,
        attributes: Vec<html5ever::Attribute>,
        _flags: ElementFlags,
    ) -> NodeId {
        self.push(NodeData::Element {
            namespace: Namespace::from_uri(&name.ns),
            name: name.local.to_string(),
            attributes: attributes.into_iter().map(from_html_attribute).collect(),
        })
    }

    fn create_comment(&self, _text: StrTendril) -> NodeId {
        self.push(NodeData::Text(String::new()))
    }

    fn create_pi(&self, _target: StrTendril, _data: StrTendril) -> NodeId {
        self.push(NodeData::Text(String::new()))
    }

    fn append(&self, parent: &NodeId, child: NodeOrText<NodeId>) {
        match child {
            NodeOrText::AppendNode(id) => {
                let mut document = self.document.borrow_mut();
                document.detach(id);
                document.attach(*parent, id);
            }
            NodeOrText::AppendText(text) => {
                self.document.borrow_mut().append_text(*parent, &text);
            }
        }
    }

    fn append_based_on_parent_node(
        &self,
        element: &NodeId,
        previous: &NodeId,
        child: NodeOrText<NodeId>,
    ) {
        let has_parent = self.document.borrow().nodes[element.0 as usize]
            .parent
            .is_some();
        if has_parent {
            self.append_before_sibling(element, child);
        } else {
            self.append(previous, child);
        }
    }

    fn append_doctype_to_document(&self, _: StrTendril, _: StrTendril, _: StrTendril) {}

    fn get_template_contents(&self, target: &NodeId) -> NodeId {
        *target
    }

    fn same_node(&self, left: &NodeId, right: &NodeId) -> bool {
        left == right
    }

    fn set_quirks_mode(&self, _mode: QuirksMode) {}

    fn append_before_sibling(&self, sibling: &NodeId, child: NodeOrText<NodeId>) {
        let new = match child {
            NodeOrText::AppendNode(id) => id,
            NodeOrText::AppendText(text) => self.push(NodeData::Text(text.to_string())),
        };
        self.document.borrow_mut().insert_before(*sibling, new);
    }

    fn add_attrs_if_missing(&self, target: &NodeId, new: Vec<html5ever::Attribute>) {
        let mut document = self.document.borrow_mut();
        if let NodeData::Element { attributes, .. } = &mut document.nodes[target.0 as usize].data {
            for attribute in new.into_iter().map(from_html_attribute) {
                if !attributes.iter().any(|known| known.name == attribute.name) {
                    attributes.push(attribute);
                }
            }
        }
    }

    fn remove_from_parent(&self, target: &NodeId) {
        self.document.borrow_mut().detach(*target);
    }

    fn reparent_children(&self, node: &NodeId, new_parent: &NodeId) {
        let mut document = self.document.borrow_mut();
        let children = std::mem::take(&mut document.nodes[node.0 as usize].children);
        for child in children {
            document.attach(*new_parent, child);
        }
    }
}

fn from_html_attribute(attribute: html5ever::Attribute) -> Attribute {
    let name = match &attribute.name.prefix {
        Some(prefix) => format!("{prefix}:{}", attribute.name.local),
        None => attribute.name.local.to_string(),
    };
    Attribute {
        name,
        value: attribute.value.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const XHTML: &str = r#"xmlns="http://www.w3.org/1999/xhtml""#;

    fn section(text: &str) -> Document {
        Document::parse_section(text, "test", &Limits::default()).unwrap()
    }

    fn body_text(document: &Document) -> String {
        document.text(document.find(Document::ROOT, "body").unwrap())
    }

    #[test]
    fn elements_that_close_themselves_do_not_swallow_the_text() {
        let document = section(&format!(
            r#"<html {XHTML}><head><title/><script src="a.js"/></head><body><a id="x"/><p>One<i/> two</p></body></html>"#
        ));
        assert_eq!(body_text(&document), "One two");
        let anchor = document.find(Document::ROOT, "a").unwrap();
        assert!(document.children(anchor).is_empty());
    }

    #[test]
    fn entities_follow_the_document_type() {
        let with_type = format!(
            r#"<?xml version="1.0"?><!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.1//EN" "x.dtd"><html {XHTML}><head/><body><p>a&nbsp;b&#233;&amp;<![CDATA[<c>]]></p></body></html>"#
        );
        assert_eq!(body_text(&section(&with_type)), "a\u{A0}bé&<c>");
        // Without the type, a browser parses it as HTML, where the entity also exists.
        let without_type = format!("<html {XHTML}><body><p>a&nbsp;b</p></body></html>");
        assert_eq!(body_text(&section(&without_type)), "a\u{A0}b");
    }

    #[test]
    fn wrong_markup_becomes_html() {
        for text in [
            "<html><body><p>One<br>two</body></html>".to_owned(),
            format!("<html {XHTML}><body><p>One<br>two</p></body></html>"),
            format!("<html {XHTML}><body><p epub:type='x'>Onetwo</p></body></html>"),
            "<p>One<b>two".to_owned(),
        ] {
            assert_eq!(body_text(&section(&text)), "Onetwo", "{text}");
        }
    }

    #[test]
    fn own_entities_are_never_expanded() {
        let bomb = format!(
            r#"<!DOCTYPE html [<!ENTITY a "aaaa"><!ENTITY b "&a;&a;">]><html {XHTML}><body><p>&b;</p></body></html>"#
        );
        let text = body_text(&section(&bomb));
        assert!(text.ends_with("&b;") && !text.contains("aa"), "{text}");
        assert!(Document::parse_xml(&bomb, "test", &Limits::default()).is_err());
    }

    #[test]
    fn html_tables_and_comments_keep_the_text_in_order() {
        let document = section("<table>One<!-- x --><tr><td>two</td></tr></table><p>three");
        assert_eq!(body_text(&document), "Onetwothree");
    }

    #[test]
    fn limits_stop_deep_and_large_documents() {
        let limits = Limits {
            depth: 50,
            nodes: 500,
            ..Limits::default()
        };
        let deep = "<div>".repeat(100);
        let wide = "<i>a</i>".repeat(20_000);
        for text in [
            deep.clone(),
            wide.clone(),
            format!("<html {XHTML}>{deep}"),
            format!("<html {XHTML}>{wide}</html>"),
        ] {
            assert!(matches!(
                Document::parse_section(&text, "test", &limits),
                Err(BookError::Limit { .. })
            ));
        }
    }
}
