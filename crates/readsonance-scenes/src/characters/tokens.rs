//! Words of a paragraph, with what separates them.

use readsonance_book::{Paragraph, is_counted};

use super::words;

/// What is between a word and the one before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Gap {
    /// Only a space.
    Space,
    /// A comma or another short stop.
    Pause,
    /// The end of a sentence, or the start of the words that somebody says.
    Sentence,
}

/// How a word is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Case {
    /// It starts with a capital letter, as a name does.
    Capital,
    /// Only capital letters, as in a title. It says nothing about names.
    AllCapital,
    /// Everything else.
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Token<'a> {
    /// The word, without the possessive ending of English.
    pub(super) text: &'a str,
    /// Counted characters of the section before it.
    pub(super) start: u32,
    pub(super) before: Gap,
    pub(super) case: Case,
    /// It has the possessive ending of English, so the next word is not part of its name.
    pub(super) is_possessive: bool,
    /// Somebody of the story says it, and not the narrator.
    pub(super) is_said: bool,
}

/// The words of a paragraph.
pub(super) fn tokens(paragraph: &Paragraph) -> Vec<Token<'_>> {
    let text = paragraph.text.as_str();
    let mut found: Vec<Token> = Vec::new();
    let mut gap = Gap::Sentence;
    let mut speech = Speech::of(text);
    let mut offset = paragraph.start;
    // The place in bytes and the offset where the open word starts.
    let mut open: Option<(usize, u32)> = None;
    let mut characters = text.char_indices().peekable();
    while let Some((place, character)) = characters.next() {
        let next = characters.peek().map(|(_, next)| *next);
        let is_inside = open.is_some()
            && matches!(character, '\'' | '’' | '-')
            && next.is_some_and(char::is_alphanumeric);
        if character.is_alphanumeric() || is_inside {
            open.get_or_insert((place, offset));
        } else {
            if let Some((from, start)) = open.take() {
                found.push(token(&text[from..place], start, gap, speech.is_open()));
                gap = Gap::Space;
            }
            speech.read(character);
            let is_short = character == '.'
                && next == Some(' ')
                && found.last().is_some_and(|last| is_abbreviation(last.text));
            if !is_short {
                gap = widest(gap, of(character));
            }
        }
        if is_counted(character) {
            offset += 1;
        }
    }
    if let Some((from, start)) = open {
        found.push(token(&text[from..], start, gap, speech.is_open()));
    }
    found
}

/// Whether the narrator or somebody of the story has the word, in one paragraph.
struct Speech {
    /// The mark that ends the open quotation.
    closes: Option<char>,
    /// The paragraph starts with a dash, as Spanish books write what somebody says. Then each dash
    /// changes between the speaker and the narrator.
    has_dashes: bool,
    is_after_dash: bool,
}

impl Speech {
    fn of(text: &str) -> Self {
        Self {
            closes: None,
            has_dashes: text.trim_start().starts_with(is_dash),
            is_after_dash: false,
        }
    }

    fn is_open(&self) -> bool {
        self.closes.is_some() || self.is_after_dash
    }

    fn read(&mut self, character: char) {
        if self.closes == Some(character) {
            self.closes = None;
        } else if self.closes.is_none() {
            self.closes = match character {
                '“' => Some('”'),
                '«' => Some('»'),
                '‘' => Some('’'),
                '"' => Some('"'),
                _ => None,
            };
        }
        if self.has_dashes && is_dash(character) {
            self.is_after_dash = !self.is_after_dash;
        }
    }
}

fn is_dash(character: char) -> bool {
    matches!(character, '—' | '–' | '―')
}

fn token(text: &str, start: u32, before: Gap, is_said: bool) -> Token<'_> {
    let whole = text;
    let text = ["'s", "’s"]
        .iter()
        .find_map(|ending| text.strip_suffix(ending))
        .unwrap_or(text);
    Token {
        text,
        start,
        before,
        case: case(text),
        is_possessive: text.len() < whole.len(),
        is_said,
    }
}

fn case(text: &str) -> Case {
    // The particle of a name such as "d'Artagnan" can be in small letters.
    let name = ["d'", "d’"]
        .iter()
        .find_map(|particle| text.strip_prefix(particle))
        .unwrap_or(text);
    let mut letters = name.chars().filter(|letter| letter.is_alphabetic());
    if !letters.next().is_some_and(char::is_uppercase) {
        return Case::Other;
    }
    let mut rest = letters.peekable();
    if rest.peek().is_some() && rest.all(char::is_uppercase) {
        Case::AllCapital
    } else {
        Case::Capital
    }
}

/// Whether a point after this word does not end the sentence.
fn is_abbreviation(word: &str) -> bool {
    let mut letters = word.chars();
    let is_initial = letters.next().is_some_and(char::is_uppercase) && letters.next().is_none();
    (is_initial && word != "I") || words::is_abbreviation(word)
}

fn of(character: char) -> Gap {
    match character {
        ' ' => Gap::Space,
        '.' | '!' | '?' | '…' | '¡' | '¿' | ':' | '"' | '“' | '”' | '«' | '»' | '‘' | '—' | '–'
        | '―' | '(' | '[' | '*' => Gap::Sentence,
        _ => Gap::Pause,
    }
}

fn widest(left: Gap, right: Gap) -> Gap {
    match (left, right) {
        (Gap::Sentence, _) | (_, Gap::Sentence) => Gap::Sentence,
        (Gap::Pause, _) | (_, Gap::Pause) => Gap::Pause,
        (Gap::Space, Gap::Space) => Gap::Space,
    }
}

#[cfg(test)]
mod tests {
    use readsonance_book::ParagraphKind;

    use super::*;

    fn read(text: &str) -> Vec<(String, u32, Gap, Case)> {
        let paragraph = Paragraph {
            kind: ParagraphKind::Text,
            start: 100,
            end: 200,
            text: text.to_owned(),
            is_boilerplate: false,
        };
        tokens(&paragraph)
            .into_iter()
            .map(|token| (token.text.to_owned(), token.start, token.before, token.case))
            .collect()
    }

    #[test]
    fn words_know_their_place_and_what_comes_before() {
        let found = read("“No,” said Mr. Darcy’s aunt. THE END of d’Artagnan");
        let expected = [
            ("No", 101, Gap::Sentence, Case::Capital),
            ("said", 105, Gap::Sentence, Case::Other),
            ("Mr", 109, Gap::Space, Case::Capital),
            ("Darcy", 112, Gap::Space, Case::Capital),
            ("aunt", 119, Gap::Space, Case::Other),
            ("THE", 124, Gap::Sentence, Case::AllCapital),
            ("END", 127, Gap::Space, Case::AllCapital),
            ("of", 130, Gap::Space, Case::Other),
            ("d’Artagnan", 132, Gap::Space, Case::Capital),
        ];
        let expected = expected.map(|(text, start, gap, case)| (text.to_owned(), start, gap, case));
        assert_eq!(found, expected);
    }
}
