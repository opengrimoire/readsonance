//! Finds the characters of a book by how their names are written.
//!
//! A name repeats, has a capital letter inside sentences, and does what people do: it has a title,
//! speaks, looks or walks. No model is needed, so this takes a moment for a whole book.

mod forms;
mod join;
mod lead;
mod tokens;
mod words;

use std::cmp::Reverse;
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

use readsonance_book::{Book, Locator, Paragraph, ParagraphKind};
use serde::{Deserialize, Serialize};

use forms::{Form, Name};
pub use lead::leader;

/// A name with fewer mentions is not a character that a reader remembers.
const LEAST_MENTIONS: usize = 8;
/// At least this share of the mentions must look like a person.
const LEAST_PERSON_SHARE: f32 = 0.08;
/// Counted characters of a part of the book, which is about 1,000 words.
const PART_LENGTH: u32 = 5_000;
/// The most characters of a book.
const MAX_CHARACTERS: usize = 40;
/// The most ways to write the name of one character.
const MAX_SPELLINGS: usize = 24;

/// The section and the characters before a name in the book.
pub type Place = (u32, u32);

/// What the book does with a name in one place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    /// Somebody of the story says the name. The person can be far away.
    Named,
    /// The narrator names the person.
    Present,
    /// The narrator says that the person speaks.
    Speaks,
}

/// A place where the book names a character.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Mention {
    /// Index of the section in the book.
    pub section: u32,
    /// Counted characters of the section before the name.
    pub offset: u32,
    /// What the book does with the name.
    pub role: Role,
}

impl Mention {
    /// The section and the characters before the name, which can be compared with other places.
    pub fn place(&self) -> Place {
        (self.section, self.offset)
    }
}

/// A way to write the name of somebody.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spelling {
    /// The name as the book writes it, with its title.
    pub text: String,
    /// How often the book writes it.
    pub count: u32,
    /// The first time. Before it, the reader does not know this name.
    pub first: Mention,
}

impl Spelling {
    /// Adds the uses of another spelling that counts as this one.
    fn add(&mut self, other: Self) {
        if other.count > self.count {
            self.text = other.text;
        }
        self.count += other.count;
        self.first = self.first.min(other.first);
    }

    /// Its words in small letters, without titles and words such as "de".
    fn words(&self) -> BTreeSet<String> {
        let words = self.text.split_whitespace();
        words
            .map(|word| word.trim_end_matches('.').to_lowercase())
            .filter(|word| words::title(word).is_none() && !words::is_particle(word))
            .collect()
    }
}

/// Somebody of the story. The names are text of the book, so they never leave the device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Character {
    /// Every way to name them, the most usual first.
    pub spellings: Vec<Spelling>,
    /// Where the book names them, in reading order. There is always one.
    pub mentions: Vec<Mention>,
    /// The first of those places. A choice about the character belongs there.
    pub place: Locator,
    /// The person said that some of the names are of one character, so they know it.
    pub is_joined: bool,
}

impl Character {
    /// The most usual way to name them.
    pub fn name(&self) -> &str {
        self.spellings
            .first()
            .map_or("", |spelling| spelling.text.as_str())
    }

    /// The names that a reader can take for one person at a place, the most usual first. Two names
    /// can turn out to be the same person late in the book. Until a name with words of both was
    /// read, only the names like the first one are here.
    pub fn names_before(&self, place: Place) -> Vec<&str> {
        let (linked, _) = self.names_read(place);
        linked.into_iter().map(|one| one.text.as_str()).collect()
    }

    /// The most usual name among those that the book has used before a place. A name can tell what
    /// happens later, so nobody sees one that they have not read. Nothing, when the reader does not
    /// know yet that all the names are of one person.
    pub fn name_before(&self, place: Place) -> Option<&str> {
        let (linked, others) = self.names_read(place);
        let name = linked.first().filter(|_| others.is_empty())?;
        Some(name.text.as_str())
    }

    /// The spellings before a place: the ones that belong to the first one, and the rest.
    fn names_read(&self, place: Place) -> (Vec<&Spelling>, Vec<&Spelling>) {
        let known = self.spellings.iter();
        let read: Vec<&Spelling> = known.filter(|one| one.first.place() < place).collect();
        let Some(first) = read.iter().min_by_key(|one| one.first) else {
            return (read, Vec::new());
        };
        if self.is_joined {
            return (read, Vec::new());
        }
        let mut words = first.words();
        loop {
            let (linked, others): (Vec<_>, Vec<_>) = read
                .iter()
                .partition(|one| !words.is_disjoint(&one.words()));
            let more: BTreeSet<String> = linked
                .iter()
                .flat_map(|one: &&Spelling| one.words())
                .collect();
            if more.len() == words.len() {
                return (linked, others);
            }
            words = more;
        }
    }

    /// Whether the narrator names them more than once in a part of the book. A single time can be a
    /// memory.
    pub fn is_present(&self, start: Place, end: Place) -> bool {
        let mentions = self.mentions_between(start, end).iter();
        mentions
            .filter(|mention| mention.role != Role::Named)
            .count()
            > 1
    }

    /// The mentions from a place to another one, without the last.
    pub fn mentions_between(&self, start: Place, end: Place) -> &[Mention] {
        let before = |place| {
            self.mentions
                .partition_point(|mention| mention.place() < place)
        };
        let (from, to) = (before(start), before(end));
        self.mentions.get(from..to).unwrap_or_default()
    }

    /// Takes everything of another character who is the same person.
    fn join(&mut self, other: Self) {
        self.mentions.extend(other.mentions);
        self.mentions.sort_unstable();
        self.spellings.extend(other.spellings);
        self.spellings = usual_first(std::mem::take(&mut self.spellings));
        self.place = self.place.min(other.place);
        self.is_joined = true;
    }
}

/// The characters of a book, the most important first.
pub fn characters(book: &Book) -> Vec<Character> {
    let found = join::join(forms::forms(book))
        .into_iter()
        .filter(|forms| is_person(forms))
        .filter_map(|forms| character(book, forms))
        .collect();
    let mut found = by_importance(found);
    found.truncate(MAX_CHARACTERS);
    found
}

/// Joins the characters that a person calls the same one, the most important first. Each pair has
/// two places that name somebody. A pair with a place that names nobody changes nothing.
pub fn joined(mut characters: Vec<Character>, pairs: &[(Place, Place)]) -> Vec<Character> {
    for (one, other) in pairs {
        let (Some(one), Some(other)) = (
            character_at(&characters, *one),
            character_at(&characters, *other),
        ) else {
            continue;
        };
        if one != other {
            let (first, second) = (one.min(other), one.max(other));
            let second = characters.remove(second);
            characters[first].join(second);
        }
    }
    by_importance(characters)
}

/// The number of the character that the book names in a place.
pub fn character_at(characters: &[Character], place: Place) -> Option<usize> {
    characters.iter().position(|character| {
        let mentions = &character.mentions;
        mentions
            .binary_search_by_key(&place, Mention::place)
            .is_ok()
    })
}

fn by_importance(mut characters: Vec<Character>) -> Vec<Character> {
    characters.sort_by_cached_key(|character| {
        let parts = Reverse(parts(character));
        let mentions = Reverse(character.mentions.len());
        (parts, mentions, character.name().to_owned())
    });
    characters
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

/// Nothing, when the names are not in the text of the book.
fn character(book: &Book, forms: Vec<(Name, Form)>) -> Option<Character> {
    let mut mentions = Vec::new();
    let mut spellings = Vec::new();
    for (_, form) in forms {
        mentions.extend(form.mentions);
        spellings.extend(form.spellings.into_values());
    }
    mentions.sort_unstable();
    let first = mentions.first()?;
    Some(Character {
        place: book.locator(first.section, first.offset)?,
        spellings: usual_first(spellings),
        mentions,
        is_joined: false,
    })
}

/// The ways to write a name, the most usual first. Those that differ only in capital letters are one.
fn usual_first(all: Vec<Spelling>) -> Vec<Spelling> {
    let mut spellings: BTreeMap<String, Spelling> = BTreeMap::new();
    for spelling in all {
        match spellings.entry(spelling.text.to_lowercase()) {
            Entry::Vacant(place) => {
                place.insert(spelling);
            }
            Entry::Occupied(mut known) => known.get_mut().add(spelling),
        }
    }
    let mut spellings: Vec<Spelling> = spellings.into_values().collect();
    spellings.sort_by(|left, right| {
        let count = right.count.cmp(&left.count);
        count.then_with(|| left.text.cmp(&right.text))
    });
    spellings.truncate(MAX_SPELLINGS);
    spellings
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
            .map(|character| (character.name().to_owned(), character.mentions.len()))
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
    fn a_person_joins_the_names_of_one_character() {
        let filler = "They talked about the weather for a long time. ".repeat(150);
        let lizzy = "Later Lizzy smiled. ".repeat(12);
        let story = format!("Then Elizabeth smiled. {filler}").repeat(10);
        let jane = format!("Here Jane smiled. {filler}").repeat(11);
        let book = book(&[&format!("<p>{lizzy}</p>"), &format!("<p>{story}{jane}</p>")]);
        let names = |all: &[Character]| -> Vec<(String, usize)> {
            let names = all
                .iter()
                .map(|one| (one.name().to_owned(), one.mentions.len()));
            names.collect()
        };
        let all = characters(&book);
        assert_eq!(
            names(&all),
            known(&[("Jane", 11), ("Elizabeth", 10), ("Lizzy", 12)])
        );
        let place = |index: usize| all[index].mentions[0].place();

        let one = joined(all.clone(), &[(place(1), place(2)), (place(2), place(1))]);
        assert_eq!(names(&one), known(&[("Lizzy", 22), ("Jane", 11)]));
        assert_eq!(one[0].place, all[2].place);
        assert_eq!(one[0].spellings.len(), 2);
        assert_eq!(character_at(&one, all[1].mentions[3].place()), Some(0));
        assert!(one[0].mentions.is_sorted());

        // Nobody has a name there.
        assert_eq!(joined(all.clone(), &[(place(1), (9, 9))]), all);
    }

    #[test]
    fn a_hostile_book_with_many_names_ends_soon() {
        // Each name is new, and all of them share words with many others.
        let word = |number: usize| {
            let letters = [number / 400, number / 20 % 20, number % 20];
            let ends = letters.map(|one| char::from(b'a' + u8::try_from(one).unwrap()));
            format!("Xo{}", ends.iter().collect::<String>())
        };
        let mut story = "Then Rocco smiled. ".repeat(30);
        for number in 0..6_000 {
            let (one, other) = (word(number), word(number / 7));
            story.push_str(&format!("Then {one} {other} smiled. "));
        }
        let long = "Mu".repeat(200);
        story.push_str(&format!("Then {long} smiled. ").repeat(20));
        let start = std::time::Instant::now();
        let all = characters(&book(&[&format!("<p>{story}</p>")]));
        assert!(start.elapsed().as_secs() < 10);
        assert!(all.iter().any(|character| character.name() == "Rocco"));
        for spelling in all.iter().flat_map(|character| &character.spellings) {
            assert!(!spelling.text.contains(&long));
        }
        assert!(all.iter().all(|one| one.spellings.len() <= MAX_SPELLINGS));
    }

    #[test]
    fn two_names_stay_apart_until_a_reader_can_know_that_they_are_one_person() {
        let spelling = |text: &str, count, offset| Spelling {
            text: text.to_owned(),
            count,
            first: Mention {
                section: 0,
                offset,
                role: Role::Speaks,
            },
        };
        let spellings = vec![
            spelling("Tom", 30, 200),
            spelling("Mr. Riddle", 9, 100),
            spelling("Tom Riddle", 2, 300),
        ];
        let mut tom = Character {
            place: Locator {
                section: 0,
                offset: 100,
                context: 0,
            },
            mentions: spellings.iter().map(|one| one.first).collect(),
            spellings,
            is_joined: false,
        };
        assert!(tom.names_before((0, 100)).is_empty());
        assert_eq!(tom.name_before((0, 100)), None);
        assert_eq!(tom.names_before((0, 150)), ["Mr. Riddle"]);
        assert_eq!(tom.name_before((0, 150)), Some("Mr. Riddle"));
        assert_eq!(tom.names_before((0, 250)), ["Mr. Riddle"]);
        assert_eq!(tom.name_before((0, 250)), None);
        assert_eq!(
            tom.names_before((0, 350)),
            ["Tom", "Mr. Riddle", "Tom Riddle"]
        );
        assert_eq!(tom.name_before((0, 350)), Some("Tom"));
        // The person who joins them knows it.
        tom.is_joined = true;
        assert_eq!(tom.names_before((0, 250)), ["Tom", "Mr. Riddle"]);
    }

    #[test]
    fn who_comes_back_is_more_important_than_who_is_named_often() {
        let once = "Then Anselmo smiled. ".repeat(40);
        let filler = "They talked about the weather for a long time. ".repeat(150);
        let again = format!("Later Rocco smiled. {filler}").repeat(10);
        let names = characters(&book(&[&format!("<p>{once}</p><p>{again}</p>")]));
        let names: Vec<_> = names.iter().map(|character| character.name()).collect();
        assert_eq!(names, ["Rocco", "Anselmo"]);
    }
}
