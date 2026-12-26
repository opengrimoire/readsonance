//! Paragraphs of a section, with their positions.

use std::collections::HashMap;

use crate::document::{Document, NodeData, NodeId, Step};
use crate::locator::is_counted;

/// What a paragraph is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParagraphKind {
    /// A title, with its level from 1 to 6.
    Heading(u8),
    /// Normal text.
    Text,
    /// A mark between two scenes, such as a line or three stars.
    Break,
}

/// The smallest unit of the analysis.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paragraph {
    /// What it is.
    pub kind: ParagraphKind,
    /// Counted characters of the section before it.
    pub start: u32,
    /// Counted characters of the section before its end.
    pub end: u32,
    /// Its text, with one space between words. Empty for a break without text.
    pub text: String,
    /// Whether it is not part of the story, such as a license or a table of contents.
    pub is_boilerplate: bool,
}

/// The text of a section.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SectionText {
    pub(crate) paragraphs: Vec<Paragraph>,
    /// Every counted character, for the context of locators.
    pub(crate) counted: Vec<char>,
    /// Counted characters before each element with an ID.
    pub(crate) anchors: Vec<(String, u32)>,
}

impl SectionText {
    /// The place of each anchor. The first one with an ID counts, as in a browser.
    pub(crate) fn anchor_offsets(&self) -> HashMap<&str, u32> {
        let mut offsets = HashMap::with_capacity(self.anchors.len());
        for (id, offset) in &self.anchors {
            offsets.entry(id.as_str()).or_insert(*offset);
        }
        offsets
    }

    /// Memory of the characters and the anchors, in bytes.
    pub(crate) fn memory(&self) -> usize {
        let anchors: usize = self
            .anchors
            .iter()
            .map(|(id, _)| size_of::<(String, u32)>() + id.len())
            .sum();
        anchors + size_of_val(self.counted.as_slice())
    }
}

/// Elements whose text never counts. The reader skips the same ones.
const SKIPPED: [&str; 6] = ["script", "style", "template", "rt", "rp", "title"];

const BLOCKS: [&str; 36] = [
    "address",
    "article",
    "aside",
    "blockquote",
    "body",
    "caption",
    "center",
    "dd",
    "details",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hr",
    "li",
    "main",
    "nav",
    "ol",
    "p",
    "pre",
    "section",
    "table",
    "td",
    "tr",
    "ul",
];

/// Values of `epub:type` and `role` for parts that are not the story.
const BOILERPLATE_TYPES: [&str; 13] = [
    "toc",
    "landmarks",
    "page-list",
    "index",
    "copyright-page",
    "colophon",
    "imprint",
    "titlepage",
    "halftitlepage",
    "loi",
    "lot",
    "bibliography",
    "doc-toc",
];

/// IDs and classes that mark the license text of public domain collections.
const BOILERPLATE_MARKS: [&str; 5] = [
    "pg-header",
    "pg-footer",
    "pg-boilerplate",
    "pgheader",
    "pg-machine-header",
];

/// Longest mark between scenes, in counted characters.
const MAX_BREAK_CHARACTERS: usize = 12;

struct Builder {
    text: SectionText,
    current: String,
    start: usize,
    pending_space: bool,
    line_breaks: u8,
    heading: Option<u8>,
    boilerplate_depth: usize,
}

impl Builder {
    fn add_text(&mut self, text: &str) {
        for character in text.chars() {
            if is_counted(character) {
                if self.line_breaks > 1 {
                    self.finish_paragraph();
                }
                self.line_breaks = 0;
                if self.current.is_empty() {
                    self.start = self.text.counted.len();
                } else if self.pending_space {
                    self.current.push(' ');
                }
                self.pending_space = false;
                self.current.push(character);
                self.text.counted.push(character);
            } else if separates_words(character) {
                self.pending_space = true;
            }
        }
    }

    fn finish_paragraph(&mut self) {
        self.pending_space = false;
        self.line_breaks = 0;
        if self.current.is_empty() {
            return;
        }
        let text = std::mem::take(&mut self.current);
        let kind = if is_break(&text) {
            ParagraphKind::Break
        } else if let Some(level) = self.heading {
            ParagraphKind::Heading(level)
        } else {
            ParagraphKind::Text
        };
        self.push(kind, self.start, text);
    }

    fn push(&mut self, kind: ParagraphKind, start: usize, text: String) {
        self.text.paragraphs.push(Paragraph {
            kind,
            start: to_offset(start),
            end: to_offset(self.text.counted.len()),
            text,
            is_boilerplate: self.boilerplate_depth > 0,
        });
    }
}

/// Reads the paragraphs of a section in document order.
pub(crate) fn read_section(document: &Document) -> SectionText {
    let mut builder = Builder {
        text: SectionText::default(),
        current: String::new(),
        start: 0,
        pending_space: false,
        line_breaks: 0,
        heading: None,
        boilerplate_depth: 0,
    };
    let Some(body) = document.find(Document::ROOT, "body") else {
        return builder.text;
    };
    let mut skipped: usize = 0;
    for step in document.walk(body) {
        match step {
            Step::Enter(id) => match document.data(id) {
                NodeData::Text(text) if skipped == 0 => builder.add_text(text),
                NodeData::Element { name, .. } => {
                    if SKIPPED.contains(&name.as_str()) {
                        skipped += 1;
                    }
                    if skipped == 0 {
                        enter(&mut builder, document, id, name);
                    }
                }
                NodeData::Text(_) | NodeData::Root => {}
            },
            Step::Leave(id) => {
                let Some(name) = document.name(id) else {
                    continue;
                };
                if skipped == 0 {
                    leave(&mut builder, document, id, name);
                }
                if SKIPPED.contains(&name) {
                    skipped -= 1;
                }
            }
        }
    }
    builder.finish_paragraph();
    builder.text
}

fn enter(builder: &mut Builder, document: &Document, id: NodeId, name: &str) {
    let is_block = BLOCKS.contains(&name);
    if is_block {
        builder.finish_paragraph();
    }
    if let Some(anchor) = document.attribute(id, "id") {
        let offset = to_offset(builder.text.counted.len());
        builder.text.anchors.push((anchor.to_owned(), offset));
    }
    if is_boilerplate(document, id) {
        builder.boilerplate_depth += 1;
    }
    match name {
        "br" => {
            builder.pending_space = true;
            builder.line_breaks = builder.line_breaks.saturating_add(1);
        }
        "hr" => builder.push(
            ParagraphKind::Break,
            builder.text.counted.len(),
            String::new(),
        ),
        _ => {
            if let Some(level) = heading_level(name) {
                builder.heading = Some(level);
            }
        }
    }
}

fn leave(builder: &mut Builder, document: &Document, id: NodeId, name: &str) {
    if BLOCKS.contains(&name) {
        builder.finish_paragraph();
    }
    if heading_level(name).is_some() {
        builder.heading = None;
    }
    if is_boilerplate(document, id) {
        builder.boilerplate_depth -= 1;
    }
}

fn heading_level(name: &str) -> Option<u8> {
    match name.as_bytes() {
        [b'h', digit @ b'1'..=b'6'] => Some(digit - b'0'),
        _ => None,
    }
}

fn is_boilerplate(document: &Document, id: NodeId) -> bool {
    let has_any = |attribute: &str, wanted: &[&str]| {
        document
            .attribute(id, attribute)
            .is_some_and(|value| value.split_whitespace().any(|part| wanted.contains(&part)))
    };
    has_any("epub:type", &BOILERPLATE_TYPES)
        || has_any("role", &BOILERPLATE_TYPES)
        || has_any("id", &BOILERPLATE_MARKS)
        || has_any("class", &BOILERPLATE_MARKS)
}

/// A soft hyphen or a joiner is inside a word. Everything else that does not count is a space.
fn separates_words(character: char) -> bool {
    !matches!(
        character,
        '\u{00AD}' | '\u{200B}'..='\u{200D}' | '\u{2060}' | '\u{FEFF}'
    )
}

/// A short line without letters or digits, such as "* * *".
fn is_break(text: &str) -> bool {
    !text.chars().any(char::is_alphanumeric)
        && !text.contains(['.', '?', '!', '…', '"', '”', '»'])
        && text.chars().filter(|c| is_counted(*c)).count() <= MAX_BREAK_CHARACTERS
}

fn to_offset(length: usize) -> u32 {
    // A section is at most as long as the limit of a text file, which fits.
    u32::try_from(length).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Limits;

    fn read(body: &str) -> SectionText {
        let text = format!(
            r#"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>No</title></head><body>{body}</body></html>"#
        );
        read_section(&Document::parse_xml(&text, "test", &Limits::default()).unwrap())
    }

    fn texts(section: &SectionText) -> Vec<&str> {
        section.paragraphs.iter().map(|p| p.text.as_str()).collect()
    }

    #[test]
    fn blocks_become_paragraphs_with_positions() {
        let section = read("<h2>Title</h2><div>\n <p>One <b>two</b>.</p><p>  </p><p>Año</p></div>");
        assert_eq!(texts(&section), ["Title", "One two.", "Año"]);
        let places: Vec<_> = section
            .paragraphs
            .iter()
            .map(|p| (p.start, p.end))
            .collect();
        assert_eq!(places, [(0, 5), (5, 12), (12, 15)]);
        assert_eq!(section.paragraphs[0].kind, ParagraphKind::Heading(2));
        assert_eq!(section.paragraphs[1].kind, ParagraphKind::Text);
    }

    #[test]
    fn invisible_characters_do_not_move_positions() {
        let plain = read("<p>water melon</p><p>x</p>");
        let changed = read("<p>wa\u{AD}ter\u{A0}\n\u{200B}melon</p>\n\n<p>\u{FEFF}x</p>");
        assert_eq!(plain, changed);
    }

    #[test]
    fn two_line_breaks_separate_paragraphs_and_one_does_not() {
        let section = read("<p>one<br/>two<br/><br/>three</p>");
        assert_eq!(texts(&section), ["one two", "three"]);
    }

    #[test]
    fn marks_between_scenes_are_breaks() {
        let section = read("<p>a</p><hr/><p>b</p><p>* * *</p><p>c</p><p>—¡!</p><p>...</p>");
        let kinds: Vec<_> = section.paragraphs.iter().map(|p| p.kind).collect();
        use ParagraphKind::{Break, Text};
        assert_eq!(kinds, [Text, Break, Text, Break, Text, Text, Text]);
    }

    #[test]
    fn scripts_styles_and_ruby_readings_do_not_count() {
        let section = read(
            "<style>p{}</style><p>漢<rp>(</rp><rt>kan</rt><rp>)</rp>字</p><script>x()</script><svg xmlns='http://www.w3.org/2000/svg'><title>t</title></svg>",
        );
        assert_eq!(texts(&section), ["漢字"]);
        assert_eq!(section.counted.len(), 2);
    }

    #[test]
    fn licenses_and_contents_are_boilerplate() {
        let section = read(
            r#"<section class="pg-boilerplate x"><p>License</p></section><nav epub:type="toc"><p>Contents</p></nav><p>Story</p>"#,
        );
        let marks: Vec<_> = section
            .paragraphs
            .iter()
            .map(|p| p.is_boilerplate)
            .collect();
        assert_eq!(marks, [true, true, false]);
    }

    #[test]
    fn anchors_know_their_place() {
        let section = read(r#"<p>one</p><p id="b">tw<a id="c"/>o</p>"#);
        assert_eq!(section.anchors, [("b".to_owned(), 3), ("c".to_owned(), 5)]);
    }
}
