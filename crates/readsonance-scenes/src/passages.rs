use readsonance_book::{Book, Paragraph, ParagraphKind};

/// A passage ends as soon as it has this many words, so dialogue does not become tiny pieces.
const ENOUGH_WORDS: usize = 80;
/// A paragraph with this many words starts its own passage.
const LONG_PARAGRAPH: usize = 160;

/// A few whole paragraphs that are read together. It is the smallest unit of the analysis.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Passage {
    /// Index of the section in the book.
    pub section: u32,
    /// Offset of the first character in the section.
    pub start: u32,
    /// Offset after the last character.
    pub end: u32,
    /// How many words it has.
    pub words: usize,
    /// A title, a break or a new section comes just before.
    pub follows_break: bool,
    /// The text. It never leaves the device.
    pub text: String,
}

/// Joins the paragraphs of a book into passages. Titles, breaks and the notes of the publisher are
/// left out.
pub fn passages(book: &Book) -> Vec<Passage> {
    let mut found = Vec::new();
    for (section, content) in (0..).zip(&book.sections) {
        let mut open: Option<Passage> = None;
        let mut follows_break = true;
        for paragraph in &content.paragraphs {
            if paragraph.is_boilerplate || paragraph.kind != ParagraphKind::Text {
                found.extend(open.take());
                follows_break = true;
                continue;
            }
            let words = paragraph.text.split_whitespace().count();
            if words >= LONG_PARAGRAPH {
                found.extend(open.take());
            }
            let passage = open.get_or_insert_with(|| Passage {
                section,
                start: paragraph.start,
                end: paragraph.start,
                words: 0,
                follows_break: std::mem::take(&mut follows_break),
                text: String::new(),
            });
            extend(passage, paragraph, words);
            if passage.words >= ENOUGH_WORDS {
                found.extend(open.take());
            }
        }
        found.extend(open);
    }
    found
}

fn extend(passage: &mut Passage, paragraph: &Paragraph, words: usize) {
    if !passage.text.is_empty() {
        passage.text.push('\n');
    }
    passage.text.push_str(&paragraph.text);
    passage.words += words;
    passage.end = paragraph.end;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::book;

    #[test]
    fn short_paragraphs_join_and_breaks_separate() {
        let line = "word ".repeat(30);
        let long = "word ".repeat(200);
        let body = format!(
            "<h1>One</h1><p>{line}</p><p>{line}</p><p>{line}</p><p>{line}</p><hr/><p>{line}</p><p>{long}</p>"
        );
        let found = passages(&book(&[&body, "<p>End.</p>"]));
        let shape: Vec<_> = found
            .iter()
            .map(|passage| (passage.section, passage.words, passage.follows_break))
            .collect();
        assert_eq!(
            shape,
            [
                (0, 90, true),
                (0, 30, false),
                (0, 30, true),
                (0, 200, false),
                (1, 1, true)
            ]
        );
        assert!(
            found
                .windows(2)
                .all(|pair| (pair[0].section, pair[0].end) <= (pair[1].section, pair[1].start))
        );
    }
}
