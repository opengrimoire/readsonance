//! Turns passages into vectors, for the experiments.

use std::path::Path;
use std::time::Instant;

use readsonance_models::files::{TEXT_MODEL, TEXT_TOKENIZER};
use readsonance_models::{TextEncoder, TextKind, load_runtime};
use readsonance_scenes::{Passage, passages};
use serde::{Deserialize, Serialize};

use crate::books::{BookEntry, Split, load};
use crate::files::{LabError, read_json, read_lines, write_lines};
use crate::listen::{THREADS, most_memory_mb};
use crate::spans::Span;

/// A passage with its vector.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Embedded {
    /// ID of the book.
    pub book: String,
    /// Index of the section.
    pub section: u32,
    /// First character in the section.
    pub start: u32,
    /// Place after the last character.
    pub end: u32,
    words: usize,
    follows_break: bool,
    text: String,
    /// What the text model says.
    pub vector: Vec<f32>,
}

/// Writes one line per passage. A training book only gives the passages of its spans and their
/// neighbors. The books of the gates are never read here.
pub fn run(
    list: &Path,
    folder: &Path,
    spans: &Path,
    runtime: &Path,
    models: &Path,
    output: &Path,
) -> Result<(), LabError> {
    let spans: Vec<Span> = read_lines(spans)?;
    load_runtime(runtime)?;
    let model = TEXT_MODEL.verify(models)?;
    let mut encoder = TextEncoder::open(&model, &TEXT_TOKENIZER.verify(models)?, THREADS)?;
    let mut lines = Vec::new();
    let (mut words, start) = (0, Instant::now());
    for entry in read_json::<Vec<BookEntry>>(list)? {
        if !matches!(entry.split, Split::Development | Split::Training) {
            continue;
        }
        let mut passages = passages(&load(folder, &entry)?);
        if entry.split == Split::Training {
            passages = near(passages, &spans, &entry.id);
        }
        for passage in passages {
            words += passage.words;
            lines.push(Embedded {
                book: entry.id.clone(),
                section: passage.section,
                start: passage.start,
                end: passage.end,
                words: passage.words,
                follows_break: passage.follows_break,
                vector: encoder.encode(&passage.text, TextKind::Passage)?,
                text: passage.text,
            });
        }
    }
    let seconds = start.elapsed().as_secs_f64();
    println!(
        "{} passages, {words} words, {seconds:.0} s, {:.0} s per 100,000 words, most memory {} MB",
        lines.len(),
        seconds * 100_000.0 / words.max(1) as f64,
        most_memory_mb()?
    );
    write_lines(output, &lines)
}

/// The passages that overlap a span of the book, with one more on each side.
fn near(passages: Vec<Passage>, spans: &[Span], book: &str) -> Vec<Passage> {
    let overlaps: Vec<bool> = passages
        .iter()
        .map(|passage| {
            spans.iter().any(|span| {
                span.book == book
                    && span.start.section == passage.section
                    && passage.start < span.end.offset
                    && passage.end > span.start.offset
            })
        })
        .collect();
    let is_near = |index: usize| {
        let around = index.saturating_sub(1)..(index + 2).min(overlaps.len());
        overlaps[around].contains(&true)
    };
    let kept: Vec<bool> = (0..overlaps.len()).map(is_near).collect();
    passages
        .into_iter()
        .zip(kept)
        .filter_map(|(passage, keep)| keep.then_some(passage))
        .collect()
}
