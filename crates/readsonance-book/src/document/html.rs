//! Reads HTML in the same way as a browser.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};

use html5ever::interface::TokenizerResult;
use html5ever::tendril::StrTendril;
use html5ever::tokenizer::{BufferQueue, Token, TokenSink, TokenSinkResult, Tokenizer};
use html5ever::tree_builder::{
    ElemName, ElementFlags, NodeOrText, QuirksMode, TreeBuilder, TreeBuilderOpts, TreeSink,
};
use html5ever::{LocalName, QualName};

use super::{
    Attribute, Document, HTML_NAMESPACE, MATHML_NAMESPACE, Namespace, NodeData, NodeId,
    SVG_NAMESPACE,
};
use crate::archive::limit;
use crate::error::{BookError, LimitKind};
use crate::limits::Limits;

/// Small pieces let a document that breaks a limit stop early.
const PIECE_BYTES: usize = 4 * 1024;

pub(super) fn parse(text: &str, file: &str, limits: &Limits) -> Result<Document, BookError> {
    let sink = HtmlSink {
        tree: RefCell::new(Tree {
            document: Document::new(),
            depths: vec![0],
            attribute_bytes: 0,
        }),
        limits,
        broken: Cell::new(None),
    };
    let options = TreeBuilderOpts {
        scripting_enabled: false,
        ..TreeBuilderOpts::default()
    };
    let tokenizer = Tokenizer::new(
        Guard {
            builder: TreeBuilder::new(sink, options),
            has_token: Cell::new(false),
        },
        html5ever::tokenizer::TokenizerOpts::default(),
    );
    let input = BufferQueue::default();
    // Places where an attribute can start, in a piece of text that is not yet a token.
    let mut open_places = 0;
    let mut rest = text;
    while !rest.is_empty() {
        let (piece, after) = rest.split_at(rest.floor_char_boundary(PIECE_BYTES));
        rest = after;
        input.push_back(StrTendril::from_slice(piece));
        run(&tokenizer, &input);
        if let Some(kind) = tokenizer.sink.builder.sink.broken.get() {
            return Err(limit(kind, file));
        }
        // The parser compares each attribute with all the other ones of its tag, so the limit must
        // work before the tag ends.
        if tokenizer.sink.has_token.replace(false) {
            open_places = 0;
        } else {
            open_places += piece.bytes().filter(|byte| starts_attribute(*byte)).count();
            if open_places > limits.attributes {
                return Err(limit(LimitKind::Attributes, file));
            }
        }
    }
    run(&tokenizer, &input);
    tokenizer.end();
    let sink = tokenizer.sink.builder.sink;
    if let Some(kind) = sink.broken.get() {
        return Err(limit(kind, file));
    }
    let document = sink.tree.into_inner().document;
    if document.max_depth() > limits.depth {
        return Err(limit(LimitKind::Depth, file));
    }
    Ok(document)
}

/// Reads all the input. The parser also stops at scripts and encodings, which do not matter here.
fn run(tokenizer: &Tokenizer<Guard<'_>>, input: &BufferQueue) {
    while !matches!(tokenizer.feed(input), TokenizerResult::Done) {}
}

fn starts_attribute(byte: u8) -> bool {
    byte.is_ascii_whitespace() || matches!(byte, b'/' | b'"' | b'\'')
}

/// Passes the tokens to the tree and notes whether there was one.
struct Guard<'l> {
    builder: TreeBuilder<NodeId, HtmlSink<'l>>,
    has_token: Cell<bool>,
}

impl TokenSink for Guard<'_> {
    type Handle = NodeId;

    fn process_token(&self, token: Token, line: u64) -> TokenSinkResult<NodeId> {
        // An error can be in the middle of a tag.
        if !matches!(token, Token::ParseError(_)) {
            self.has_token.set(true);
        }
        if self.builder.sink.broken.get().is_some() {
            return TokenSinkResult::Continue;
        }
        self.builder.process_token(token, line)
    }

    fn end(&self) {
        self.builder.end();
    }

    fn adjusted_current_node_present_but_not_in_html_namespace(&self) -> bool {
        self.builder
            .adjusted_current_node_present_but_not_in_html_namespace()
    }
}

struct Tree {
    document: Document,
    /// Elements around each node when it was added. A node that moves later takes its children with
    /// their old depths, so the real depth is measured again at the end.
    depths: Vec<usize>,
    attribute_bytes: u64,
}

impl Tree {
    fn attach(&mut self, parent: NodeId, child: NodeId) -> usize {
        self.document.attach(parent, child);
        self.deepen(parent, child)
    }

    fn deepen(&mut self, parent: NodeId, child: NodeId) -> usize {
        let depth = self.depths[parent.0 as usize] + 1;
        self.depths[child.0 as usize] = depth;
        depth
    }
}

/// Builds the tree. After a limit breaks, the tree no longer changes.
struct HtmlSink<'l> {
    tree: RefCell<Tree>,
    limits: &'l Limits,
    broken: Cell<Option<LimitKind>>,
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

impl HtmlSink<'_> {
    fn push(&self, data: NodeData) -> NodeId {
        let mut tree = self.tree.borrow_mut();
        if tree.document.nodes.len() > self.limits.nodes {
            self.broken.set(Some(LimitKind::Nodes));
        }
        if self.broken.get().is_some() {
            return Document::ROOT;
        }
        tree.depths.push(0);
        tree.document.push(data)
    }

    /// Changes the tree and checks the depth of the node that moved.
    fn change(&self, action: impl FnOnce(&mut Tree) -> usize) {
        if self.broken.get().is_none() && action(&mut self.tree.borrow_mut()) > self.limits.depth {
            self.broken.set(Some(LimitKind::Depth));
        }
    }

    /// Copies attributes. The parser repeats an element that is not closed in each new paragraph,
    /// so a short document can ask for many copies of a long value.
    fn copy(&self, attributes: Vec<html5ever::Attribute>) -> Vec<Attribute> {
        let bytes: usize = attributes
            .iter()
            .map(|attribute| attribute.name.local.len() + attribute.value.len())
            .sum();
        let mut tree = self.tree.borrow_mut();
        tree.attribute_bytes = tree.attribute_bytes.saturating_add(bytes as u64);
        if tree.attribute_bytes > self.limits.text_bytes {
            self.broken.set(Some(LimitKind::Attributes));
            return Vec::new();
        }
        attributes.into_iter().map(from_html_attribute).collect()
    }
}

impl TreeSink for HtmlSink<'_> {
    type Handle = NodeId;
    type Output = Document;
    type ElemName<'a>
        = SinkName
    where
        Self: 'a;

    fn finish(self) -> Document {
        self.tree.into_inner().document
    }

    fn parse_error(&self, _message: Cow<'static, str>) {}

    fn get_document(&self) -> NodeId {
        Document::ROOT
    }

    fn elem_name<'a>(&'a self, target: &'a NodeId) -> SinkName {
        let tree = self.tree.borrow();
        let (uri, name) = match tree.document.data(*target) {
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
        let attributes = self.copy(attributes);
        self.push(NodeData::Element {
            namespace: Namespace::from_uri(&name.ns),
            name: name.local.to_string(),
            attributes,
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
            NodeOrText::AppendNode(id) => self.change(|tree| {
                tree.document.detach(id);
                tree.attach(*parent, id)
            }),
            NodeOrText::AppendText(text) => {
                if self.tree.borrow_mut().document.extend_text(*parent, &text) {
                    return;
                }
                let id = self.push(NodeData::Text(text.to_string()));
                self.change(|tree| tree.attach(*parent, id));
            }
        }
    }

    fn append_based_on_parent_node(
        &self,
        element: &NodeId,
        previous: &NodeId,
        child: NodeOrText<NodeId>,
    ) {
        let has_parent = self.tree.borrow().document.nodes[element.0 as usize]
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
        self.change(|tree| match tree.document.insert_before(*sibling, new) {
            Some(parent) => tree.deepen(parent, new),
            None => 0,
        });
    }

    fn add_attrs_if_missing(&self, target: &NodeId, new: Vec<html5ever::Attribute>) {
        let new = self.copy(new);
        let mut tree = self.tree.borrow_mut();
        let node = &mut tree.document.nodes[target.0 as usize];
        if let NodeData::Element { attributes, .. } = &mut node.data {
            for attribute in new {
                if attributes.len() < self.limits.attributes
                    && !attributes.iter().any(|known| known.name == attribute.name)
                {
                    attributes.push(attribute);
                }
            }
        }
    }

    fn remove_from_parent(&self, target: &NodeId) {
        self.change(|tree| {
            tree.document.detach(*target);
            0
        });
    }

    fn reparent_children(&self, node: &NodeId, new_parent: &NodeId) {
        self.change(|tree| {
            let children = std::mem::take(&mut tree.document.nodes[node.0 as usize].children);
            let mut deepest = 0;
            for child in children {
                deepest = deepest.max(tree.attach(*new_parent, child));
            }
            deepest
        });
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

    fn broken(text: &str, limits: &Limits) -> LimitKind {
        match parse(text, "test", limits) {
            Err(BookError::Limit { kind, .. }) => kind,
            other => panic!("expected a limit, got {:?}", other.map(|_| "a document")),
        }
    }

    #[test]
    fn hostile_documents_stop_early() {
        let limits = Limits::default();
        let open: String = (0..400).map(|n| format!("<b x={n}>")).collect();
        let paragraphs = "<p>".repeat(1_000_000);
        assert_eq!(
            broken(&format!("{open}{paragraphs}"), &limits),
            LimitKind::Nodes
        );
        assert_eq!(
            broken(&"<div>".repeat(1_000_000), &limits),
            LimitKind::Depth
        );
        assert_eq!(
            broken(
                &format!("<table>{}", "<br>".repeat(limits.nodes + 1)),
                &limits
            ),
            LimitKind::Nodes
        );
        let attributes: String = (0..1_000_000).map(|n| format!(" a{n}")).collect();
        assert_eq!(
            broken(&format!("<p{attributes}>"), &limits),
            LimitKind::Attributes
        );
    }

    #[test]
    fn copies_of_long_attributes_stop() {
        let limits = Limits {
            text_bytes: 100_000,
            ..Limits::default()
        };
        let value = "a".repeat(5_000);
        let text = format!("<p><b title={value}>{}", "</p><p>x".repeat(100));
        assert_eq!(broken(&text, &limits), LimitKind::Attributes);
    }

    #[test]
    fn long_values_and_comments_are_normal() {
        let limits = Limits::default();
        let image = "A".repeat(5_000_000);
        let comment = "word ".repeat(5_000);
        let text = format!("<p>a<img src='data:image/png;base64,{image}'><!-- {comment} -->b");
        let document = parse(&text, "test", &limits).unwrap();
        assert_eq!(document.text(Document::ROOT, usize::MAX), "ab");
    }
}
