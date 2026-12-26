//! The places that are labeled by hand or by a model.
//!
//! They are chosen before any method exists and without looking at how a method splits a book, so
//! they cannot favor one. They cover each book evenly, as a reader would find them.

use std::fs;
use std::path::Path;

use readsonance_book::{Book, Locator, Paragraph, ParagraphKind};
use serde::{Deserialize, Serialize};

use crate::books::{BookEntry, Split, load};
use crate::files::{LabError, read_json, write_lines};
use crate::random::Random;

const MIN_WORDS: usize = 220;
const MAX_WORDS: usize = 450;
const SEED: u64 = 20_261_224;

/// A place in a book, without its text.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Span {
    /// Its own ID.
    pub id: String,
    /// ID of the book.
    pub book: String,
    /// What the book may be used for.
    pub split: Split,
    /// First character.
    pub start: Locator,
    /// The place after the last character.
    pub end: Locator,
}

struct Candidate<'b> {
    section: u32,
    paragraphs: &'b [Paragraph],
    words_before: usize,
}

/// Chooses `count` places in each book and writes their text into a separate folder.
pub fn choose(
    list: &Path,
    folder: &Path,
    count: usize,
    output: &Path,
    texts: &Path,
) -> Result<(), LabError> {
    fs::create_dir_all(texts)?;
    let mut spans = Vec::new();
    for entry in read_json::<Vec<BookEntry>>(list)? {
        let book = load(folder, &entry)?;
        let chosen = choose_in_book(&book, &entry, count)?;
        let mut text = String::new();
        for (span, passage) in &chosen {
            text.push_str(&format!("=== {} ===\n{passage}\n\n", span.id));
        }
        fs::write(texts.join(format!("{}.txt", entry.id)), text)?;
        println!("{}: {} spans", entry.id, chosen.len());
        spans.extend(chosen.into_iter().map(|(span, _)| span));
    }
    write_lines(output, &spans)
}

fn count_words(paragraph: &Paragraph) -> usize {
    paragraph.text.split_whitespace().count()
}

/// Every run of whole paragraphs that is long enough and does not cross a title or a break.
fn candidates(book: &Book) -> (Vec<Candidate<'_>>, usize) {
    let mut found = Vec::new();
    let mut words_before = 0;
    for (index, section) in (0..).zip(&book.sections) {
        for (first, paragraph) in section.paragraphs.iter().enumerate() {
            if paragraph.is_boilerplate {
                continue;
            }
            let mut words = 0;
            for (length, next) in (1..).zip(&section.paragraphs[first..]) {
                if next.kind != ParagraphKind::Text || next.is_boilerplate {
                    break;
                }
                words += count_words(next);
                if words > MAX_WORDS {
                    break;
                }
                if words >= MIN_WORDS {
                    found.push(Candidate {
                        section: index,
                        paragraphs: &section.paragraphs[first..first + length],
                        words_before,
                    });
                    break;
                }
            }
            words_before += count_words(paragraph);
        }
    }
    (found, words_before)
}

fn choose_in_book(
    book: &Book,
    entry: &BookEntry,
    count: usize,
) -> Result<Vec<(Span, String)>, LabError> {
    let (candidates, words) = candidates(book);
    let mut random = Random::new(SEED, &entry.id);
    let mut chosen: Vec<(Span, String)> = Vec::new();
    for part in 0..count {
        let range = words * part / count..words * (part + 1) / count;
        let last_end = chosen
            .last()
            .map(|(span, _)| (span.end.section, span.end.offset));
        let in_part: Vec<_> = candidates
            .iter()
            .filter(|candidate| range.contains(&candidate.words_before))
            .filter(|candidate| {
                last_end.is_none_or(|end| (candidate.section, candidate.paragraphs[0].start) >= end)
            })
            .collect();
        if in_part.is_empty() {
            continue;
        }
        let candidate = in_part[random.below(in_part.len())];
        let last = candidate.paragraphs.len() - 1;
        let place = |offset| {
            book.locator(candidate.section, offset)
                .ok_or("a span is outside its book")
        };
        let span = Span {
            id: format!("{}-{:02}", entry.id, part + 1),
            book: entry.id.clone(),
            split: entry.split,
            start: place(candidate.paragraphs[0].start)?,
            end: place(candidate.paragraphs[last].end)?,
        };
        let texts: Vec<_> = candidate
            .paragraphs
            .iter()
            .map(|p| p.text.as_str())
            .collect();
        chosen.push((span, texts.join("\n")));
    }
    Ok(chosen)
}
