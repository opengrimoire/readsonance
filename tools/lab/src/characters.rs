//! Compares the characters that the app finds with lists that somebody made from the same books.

use std::fs::File;
use std::path::Path;
use std::time::Instant;

use readsonance_book::{Book, Limits, Locator};
use readsonance_scenes::{Character, characters, leader};
use serde::Deserialize;

use crate::files::{LabError, read_json, read_lines};
use crate::scenes::Cues;

/// How many characters of the app are looked at, because the app shows about this many.
const SHOWN: usize = 10;
/// How many of them get a theme.
const THEMES: usize = 5;

/// The characters of one book.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code, reason = "the list documents each choice")]
struct List {
    book: String,
    language: String,
    main: Vec<Person>,
    others: Vec<Person>,
    not_characters: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code, reason = "the list documents each choice")]
struct Person {
    name: String,
    forms: Vec<String>,
    /// Forms that other persons have too.
    #[serde(default)]
    shared: Vec<String>,
}

impl Person {
    fn has(&self, form: &str) -> bool {
        let is_same = |known: &String| known.to_lowercase() == form.to_lowercase();
        self.forms.iter().any(is_same) || self.shared.iter().any(is_same)
    }
}

/// Prints the found characters of each list, and how many are right.
pub fn run(books: &Path, lists: &Path) -> Result<(), LabError> {
    let mut paths: Vec<_> = lists
        .read_dir()?
        .map(|entry| Ok(entry?.path()))
        .collect::<Result<_, std::io::Error>>()?;
    paths.sort();
    let (mut in_themes, mut in_shown, mut strangers, mut mains) = (0, 0, 0, 0);
    for path in &paths {
        let list: List = read_json(path)?;
        let file = File::open(books.join(format!("{}.epub", list.book)))?;
        let book = Book::read(file, Limits::default())?;
        let start = Instant::now();
        let found = characters(&book);
        let time = start.elapsed();

        println!("{} ({} ms)", list.book, time.as_millis());
        for (rank, character) in found.iter().take(SHOWN).enumerate() {
            println!("  {:2} {}", rank + 1, describe(character, &list));
        }
        let place = |person: &Person| {
            let is_same = |character: &Character| {
                who(&list, character).is_some_and(|known| std::ptr::eq(known, person))
            };
            found.iter().position(is_same)
        };
        for person in &list.main {
            let place = place(person);
            mains += 1;
            in_themes += usize::from(place.is_some_and(|place| place < THEMES));
            in_shown += usize::from(place.is_some_and(|place| place < SHOWN));
            if place.is_none_or(|place| place >= THEMES) {
                let place = place.map_or("nowhere".to_owned(), |place| (place + 1).to_string());
                println!("     {} is at {place}", person.name);
            }
        }
        let shown = found.iter().take(SHOWN);
        strangers += shown
            .filter(|character| who(&list, character).is_none())
            .count();
    }
    let count = paths.len() as f32;
    println!(
        "of {} main characters per book, {:.2} are in the first {THEMES} and {:.2} in the first {SHOWN}; {:.2} of the first {SHOWN} are not a person",
        mains as f32 / count,
        in_themes as f32 / count,
        in_shown as f32 / count,
        strangers as f32 / count,
    );
    Ok(())
}

/// The person with the usual name of a character.
fn who<'a>(list: &'a List, character: &Character) -> Option<&'a Person> {
    let mut people = list.main.iter().chain(&list.others);
    let mut known = character.spellings.iter().take(3);
    known
        .find_map(|form| people.clone().find(|person| person.has(&form.text)))
        .or_else(|| people.find(|person| person.has(character.name())))
}

fn describe(character: &Character, list: &List) -> String {
    let who = who(list, character).map_or("NOBODY", |person| person.name.as_str());
    let forms: Vec<_> = character
        .spellings
        .iter()
        .take(8)
        .map(|form| form.text.as_str())
        .collect();
    format!(
        "{who}: {} x {}",
        character.mentions.len(),
        forms.join(" | ")
    )
}

/// Prints who leads the scenes of each book.
pub fn leaders(cues: &Path, books: &Path) -> Result<(), LabError> {
    for Cues { book: id, sheet } in read_lines::<Cues>(cues)? {
        let file = File::open(books.join(format!("{id}.epub")))?;
        let book = Book::read(file, Limits::default())?;
        let found = characters(&book);
        let place = |place: Locator| (place.section, place.offset);
        let leaders: Vec<_> = sheet
            .scenes
            .iter()
            .map(|scene| leader(&found, place(scene.start), place(scene.end)))
            .collect();
        let led = leaders.iter().flatten().count();
        println!("{id}: {led} of {} scenes have a leader", leaders.len());
        for (index, character) in found.iter().enumerate() {
            let led: Vec<_> = (0..)
                .zip(&leaders)
                .filter(|(_, leader)| **leader == Some(index))
                .map(|(scene, _): (usize, _)| scene)
                .collect();
            if index < THEMES || led.len() > 1 {
                println!("  {:2} {}: {led:?}", index + 1, character.name());
            }
        }
    }
    Ok(())
}
