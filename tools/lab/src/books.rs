//! The public domain books of the lab.

use std::fs::File;
use std::io::{BufReader, Read, Seek};
use std::path::Path;

use readsonance_book::{Book, Limits};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::files::{LabError, read_json};

/// What a book may be used for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Split {
    /// Fit the light classifier. Never measured.
    Training,
    /// Compare methods and choose numbers.
    Development,
    /// The gate. Opened once.
    TestA,
    /// The second gate, only if the first one fails.
    TestB,
}

/// One entry of the list of books.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code, reason = "the list documents each book completely")]
pub struct BookEntry {
    /// Name of its files.
    pub id: String,
    /// Number in Project Gutenberg.
    pub gutenberg: u32,
    /// Title.
    pub title: String,
    /// Author.
    pub author: String,
    /// Language of the text.
    pub language: String,
    /// What it may be used for.
    pub split: Split,
    /// Hash of the file that was measured.
    pub sha256: String,
}

/// Reads one book of the list.
pub fn load(folder: &Path, entry: &BookEntry) -> Result<Book, LabError> {
    let path = folder.join(format!("{}.epub", entry.id));
    let in_file = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
    let mut file = BufReader::new(File::open(&path).map_err(|error| in_file(&error))?);
    let mut hasher = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    let hash: String = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if hash != entry.sha256 {
        // Project Gutenberg builds its files again from time to time. Locators find their text.
        eprintln!(
            "warning: {} is not the file that was measured",
            path.display()
        );
    }
    file.rewind()?;
    Ok(Book::read(file, Limits::default()).map_err(|error| in_file(&error))?)
}

/// Prints the size and the first chapters of each book.
pub fn outline(list: &Path, folder: &Path) -> Result<(), LabError> {
    for entry in read_json::<Vec<BookEntry>>(list)? {
        let book = load(folder, &entry)?;
        let story = || {
            book.sections
                .iter()
                .flat_map(|section| &section.paragraphs)
                .filter(|paragraph| !paragraph.is_boilerplate)
        };
        let words: usize = story().map(|p| p.text.split_whitespace().count()).sum();
        let chapters = book.chapters();
        println!(
            "{}: {} sections, {} paragraphs, {words} words, {} chapters",
            entry.id,
            book.sections.len(),
            story().count(),
            chapters.len()
        );
        for chapter in chapters.iter().take(6) {
            let place = chapter.start;
            println!("  {}:{} {}", place.section, place.offset, chapter.title);
        }
    }
    Ok(())
}
