//! Search in the text of a book.

use serde::Serialize;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::locator::{Locator, is_counted};
use crate::text::Paragraph;

/// How many characters of the paragraph a result shows on each side.
const AROUND: usize = 60;

/// A place where the text that a person looks for appears.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Found {
    /// Where it starts.
    pub start: Locator,
    /// How many counted characters it has.
    pub length: u32,
    /// The text before it.
    pub before: String,
    /// The text itself, as the book writes it.
    pub text: String,
    /// The text after it.
    pub after: String,
}

/// A result inside one section.
pub(crate) struct Place {
    pub(crate) start: u32,
    length: u32,
    before: String,
    text: String,
    after: String,
}

impl Place {
    pub(crate) fn at(self, start: Locator) -> Found {
        Found {
            start,
            length: self.length,
            before: self.before,
            text: self.text,
            after: self.after,
        }
    }
}

/// A text without letter case, accents and repeated spaces.
pub(crate) struct Query(Vec<char>);

impl Query {
    pub(crate) fn new(text: &str) -> Self {
        let words: Vec<_> = text.split_whitespace().collect();
        Self(words.join(" ").chars().flat_map(simplify).collect())
    }

    /// The places of a paragraph that hold the text, without overlaps.
    pub(crate) fn find(&self, paragraph: &Paragraph) -> Vec<Place> {
        if self.0.is_empty() {
            return Vec::new();
        }
        let characters: Vec<char> = paragraph.text.chars().collect();
        // Each simple character remembers the character that it comes from.
        let simple: Vec<(char, usize)> = characters
            .iter()
            .enumerate()
            .flat_map(|(index, character)| simplify(*character).map(move |c| (c, index)))
            .collect();
        let mut places = Vec::new();
        let mut from = 0;
        while let Some(window) = simple.get(from..from + self.0.len()) {
            if window
                .iter()
                .zip(&self.0)
                .all(|((c, _), wanted)| c == wanted)
            {
                let first = window[0].1;
                let end = window[window.len() - 1].1 + 1;
                places.push(place(paragraph.start, &characters, first, end));
                from += self.0.len();
            } else {
                from += 1;
            }
        }
        places
    }
}

/// A letter in lower case without its accents. A lone accent disappears.
fn simplify(character: char) -> impl Iterator<Item = char> {
    std::iter::once(character)
        .nfd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
}

fn place(start: u32, characters: &[char], first: usize, end: usize) -> Place {
    let count = |part: &[char]| {
        u32::try_from(part.iter().filter(|c| is_counted(**c)).count()).unwrap_or(u32::MAX)
    };
    let text = |part: &[char]| part.iter().collect();
    Place {
        start: start.saturating_add(count(&characters[..first])),
        length: count(&characters[first..end]),
        before: text(&characters[first.saturating_sub(AROUND)..first]),
        text: text(&characters[first..end]),
        after: text(&characters[end..(end + AROUND).min(characters.len())]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::ParagraphKind;

    fn find(query: &str, text: &str) -> Vec<(u32, u32, String)> {
        let paragraph = Paragraph {
            kind: ParagraphKind::Text,
            start: 100,
            end: 0,
            text: text.to_owned(),
            is_boilerplate: false,
        };
        Query::new(query)
            .find(&paragraph)
            .into_iter()
            .map(|place| (place.start, place.length, place.text))
            .collect()
    }

    #[test]
    fn case_accents_and_spaces_do_not_matter() {
        assert_eq!(
            find(" esta  AQUI", "¿Está aquí? Está aquí."),
            [
                (101, 8, "Está aquí".to_owned()),
                (110, 8, "Está aquí".to_owned())
            ]
        );
    }

    #[test]
    fn an_empty_query_finds_nothing() {
        assert!(find("  ", "text").is_empty());
        assert!(find("longer than the text", "text").is_empty());
    }

    #[test]
    fn a_result_shows_the_text_around_it() {
        let paragraph = Paragraph {
            kind: ParagraphKind::Text,
            start: 0,
            end: 0,
            text: "one two three".to_owned(),
            is_boilerplate: false,
        };
        let places = Query::new("two").find(&paragraph);
        assert_eq!(
            (places[0].before.as_str(), places[0].after.as_str()),
            ("one ", " three")
        );
    }
}
