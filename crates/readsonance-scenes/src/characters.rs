//! Finds the characters of a book by how their names are written.
//!
//! A name repeats, has a capital letter inside sentences, and does what people do: it has a title,
//! speaks, looks or walks. No model is needed, so this takes a moment for a whole book.

mod forms;
mod join;
mod tokens;
mod words;

use std::cmp::Reverse;
use std::collections::HashSet;

use readsonance_book::{Book, Paragraph, ParagraphKind};

use forms::{Form, Name};

/// A name with fewer mentions is not a character that a reader remembers.
const LEAST_MENTIONS: usize = 8;
/// At least this share of the mentions must look like a person.
const LEAST_PERSON_SHARE: f32 = 0.08;
/// Counted characters of a part of the book, which is about 1,000 words.
const PART_LENGTH: u32 = 5_000;
/// The most characters of a book.
const MAX_CHARACTERS: usize = 40;

/// A place where the book names a character.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Mention {
    /// Index of the section in the book.
    pub section: u32,
    /// Counted characters of the section before the name.
    pub offset: u32,
}

/// Somebody of the story. The names are text of the book, so they never leave the device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Character {
    /// The most usual way to name them.
    pub name: String,
    /// Every way to name them, the most usual first.
    pub forms: Vec<String>,
    /// Where the book names them, in reading order.
    pub mentions: Vec<Mention>,
}

/// The characters of a book, the most important first.
pub fn characters(book: &Book) -> Vec<Character> {
    let mut found: Vec<Character> = join::join(forms::forms(book))
        .into_iter()
        .filter(|forms| is_person(forms))
        .map(character)
        .collect();
    found.sort_by_cached_key(|character| {
        let parts = Reverse(parts(character));
        let mentions = Reverse(character.mentions.len());
        (parts, mentions, character.name.clone())
    });
    found.truncate(MAX_CHARACTERS);
    found
}

/// In how many parts of the book somebody is named. A person of a single story inside the book has
/// many mentions, but the reader does not meet them again.
fn parts(character: &Character) -> usize {
    let part = |mention: &Mention| (mention.section, mention.offset / PART_LENGTH);
    let mut parts: Vec<_> = character.mentions.iter().map(part).collect();
    parts.dedup();
    parts.len()
}

/// The paragraphs of the story, with their section.
fn story(book: &Book) -> impl Iterator<Item = (u32, &Paragraph)> {
    let sections = (0..).zip(&book.sections);
    sections.flat_map(|(section, content)| {
        let paragraphs = content.paragraphs.iter();
        paragraphs
            .filter(|paragraph| !paragraph.is_boilerplate && paragraph.kind == ParagraphKind::Text)
            .map(move |paragraph| (section, paragraph))
    })
}

fn is_person(forms: &[(Name, Form)]) -> bool {
    let sum = |count: fn(&Form) -> u32| -> u32 { forms.iter().map(|(_, form)| count(form)).sum() };
    let mentions = sum(|form| form.mentions.len() as u32);
    let as_person = sum(|form| form.as_person);
    let as_other = sum(|form| form.as_place + form.with_article);
    mentions as usize >= LEAST_MENTIONS
        && as_person as f32 >= mentions as f32 * LEAST_PERSON_SHARE
        && as_person >= as_other
}

fn character(forms: Vec<(Name, Form)>) -> Character {
    let mut mentions = Vec::new();
    let mut written = Vec::new();
    for (_, form) in forms {
        mentions.extend(form.mentions);
        written.extend(form.written);
    }
    mentions.sort_unstable();
    written.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(&right.0)));
    let mut seen = HashSet::new();
    let mut names: Vec<String> = written.into_iter().map(|(name, _)| name).collect();
    names.retain(|name| seen.insert(name.to_lowercase()));
    Character {
        name: names.first().cloned().unwrap_or_default(),
        forms: names,
        mentions,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::book;

    /// The characters of a book that says each sentence ten times.
    fn found(sentences: &[&str]) -> Vec<(String, usize)> {
        let text = sentences.join(" ").repeat(10).replace(".", ". ");
        characters(&book(&[&format!("<p>{text}</p>")]))
            .into_iter()
            .map(|character| (character.name, character.mentions.len()))
            .collect()
    }

    fn known(expected: &[(&str, usize)]) -> Vec<(String, usize)> {
        let owned = expected
            .iter()
            .map(|(name, count)| ((*name).to_owned(), *count));
        owned.collect()
    }

    #[test]
    fn one_person_has_many_names() {
        let names = found(&[
            "Then Mr. Darcy smiled.",
            "Later Darcy said nothing.",
            "Here Fitzwilliam Darcy walked alone.",
        ]);
        assert_eq!(names.len(), 1);
        assert_eq!(names[0].1, 30);
    }

    #[test]
    fn two_members_of_a_family_are_two_persons() {
        let names = found(&["Then Mr. Bennet smiled.", "Later Mrs. Bennet cried."]);
        assert_eq!(names, known(&[("Mr. Bennet", 10), ("Mrs. Bennet", 10)]));
    }

    #[test]
    fn a_place_is_not_a_character() {
        let names = found(&[
            "They lived in Lambton.",
            "He went into Lambton.",
            "Then Jim cried.",
        ]);
        assert_eq!(names, known(&[("Jim", 10)]));
    }

    #[test]
    fn a_saint_is_not_the_person_with_the_same_name() {
        let names = found(&["Then St. John smiled.", "Later John cried."]);
        assert_eq!(names, known(&[("John", 10), ("St. John", 10)]));
    }

    #[test]
    fn a_person_can_be_only_called() {
        let names = found(&["Come here, Primitivo.", "Le dio a Primitivo la llave."]);
        assert_eq!(names, known(&[("Primitivo", 20)]));
    }

    #[test]
    fn what_somebody_owns_is_not_a_part_of_the_name() {
        let names = found(&["Then Silver’s Embassy burned.", "Later Silver laughed."]);
        assert_eq!(names, known(&[("Silver", 20)]));
    }

    #[test]
    fn who_comes_back_is_more_important_than_who_is_named_often() {
        let once = "Then Anselmo smiled. ".repeat(40);
        let filler = "They talked about the weather for a long time. ".repeat(150);
        let again = format!("Later Rocco smiled. {filler}").repeat(10);
        let names = characters(&book(&[&format!("<p>{once}</p><p>{again}</p>")]));
        let names: Vec<_> = names
            .iter()
            .map(|character| character.name.as_str())
            .collect();
        assert_eq!(names, ["Rocco", "Anselmo"]);
    }
}
