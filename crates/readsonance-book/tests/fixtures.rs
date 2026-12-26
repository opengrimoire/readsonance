//! Checks what Rust reads in the shared fixtures. The reader is tested against the same files.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test stops at the first surprise"
)]

use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use readsonance_book::{Book, Chapter, Found, Limits, Locator};
use serde::Serialize;
use zip::write::{SimpleFileOptions, ZipWriter};

const WRITE: &str = "READSONANCE_WRITE_FIXTURES";
/// The search that the reader shows in its tests. It ignores case and accents.
const QUERY: &str = "asi";

#[derive(Serialize)]
struct Expected {
    title: Option<String>,
    authors: Vec<String>,
    language: Option<String>,
    cover: Option<String>,
    sections: Vec<ExpectedSection>,
    chapters: Vec<Chapter>,
    /// The results of [`QUERY`].
    found: Vec<Found>,
}

#[derive(Serialize)]
struct ExpectedSection {
    path: String,
    length: u32,
    paragraphs: Vec<ExpectedParagraph>,
}

#[derive(Serialize)]
struct ExpectedParagraph {
    offset: u32,
    context: u32,
    start: String,
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn add_folder(zip: &mut ZipWriter<Cursor<Vec<u8>>>, root: &Path, folder: &Path) {
    let mut entries: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            add_folder(zip, root, &path);
        } else {
            let name = path.strip_prefix(root).unwrap().to_str().unwrap();
            zip.start_file(name.replace('\\', "/"), SimpleFileOptions::default())
                .unwrap();
            zip.write_all(&std::fs::read(&path).unwrap()).unwrap();
        }
    }
}

fn read(name: &str) -> Book {
    let root = fixtures().join("books").join(name);
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    add_folder(&mut zip, &root, &root);
    Book::read(zip.finish().unwrap(), Limits::default()).unwrap()
}

fn expected(book: &Book) -> Expected {
    let section = |(index, section): (usize, &readsonance_book::Section)| ExpectedSection {
        path: section.path.clone(),
        length: section.length(),
        paragraphs: section
            .paragraphs
            .iter()
            .filter(|paragraph| paragraph.end > paragraph.start)
            .map(|paragraph| {
                let place = book
                    .locator(u32::try_from(index).unwrap(), paragraph.start)
                    .unwrap();
                ExpectedParagraph {
                    offset: place.offset,
                    context: place.context,
                    start: paragraph.text.chars().take(24).collect(),
                }
            })
            .collect(),
    };
    Expected {
        title: book.metadata.title.clone(),
        authors: book.metadata.authors.clone(),
        language: book.metadata.language.clone(),
        cover: book.metadata.cover.clone(),
        sections: book.sections.iter().enumerate().map(section).collect(),
        chapters: book.chapters(),
        found: book.search(QUERY, 20),
    }
}

#[test]
fn the_expected_locators_are_current() {
    for name in ["alice", "quiroga", "rules", "hostile"] {
        let mut text = serde_json::to_string_pretty(&expected(&read(name))).unwrap();
        text.push('\n');
        let path = fixtures().join("locators").join(format!("{name}.json"));
        if std::env::var_os(WRITE).is_some() {
            std::fs::write(&path, &text).unwrap();
        }
        let known = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            known.replace("\r\n", "\n") == text,
            "{name} changed. If this is on purpose, set {WRITE}=1 and run this test again."
        );
    }
}

#[test]
fn every_paragraph_is_found_again() {
    for name in ["alice", "quiroga", "rules"] {
        let book = read(name);
        for (index, section) in book.sections.iter().enumerate() {
            for paragraph in &section.paragraphs {
                let place = book
                    .locator(u32::try_from(index).unwrap(), paragraph.start)
                    .unwrap();
                let moved = Locator {
                    offset: place.offset.saturating_sub(1),
                    ..place
                };
                assert_eq!(
                    book.resolve(place),
                    Some(place),
                    "{name}: {}",
                    paragraph.text
                );
                assert!(book.resolve(moved).is_some());
            }
        }
    }
}
