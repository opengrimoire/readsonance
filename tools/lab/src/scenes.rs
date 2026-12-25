//! Makes the cue sheets of the books and compares them with the labels.

use std::collections::BTreeMap;
use std::path::Path;

use readsonance_book::Book;
use readsonance_music::vocabulary::Tags;
use readsonance_scenes::{CueSheet, Impression, Passage, Scene, cue_sheet, passages};
use serde::{Deserialize, Serialize};

use crate::books::{BookEntry, load};
use crate::embed::Embedded;
use crate::files::{LabError, read_json, read_lines, write_lines};
use crate::labels::{Label, correlation};
use crate::spans::Span;

/// The cue sheet of one book.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cues {
    /// ID of the book.
    pub book: String,
    /// Its scenes.
    pub sheet: CueSheet,
}

/// Splits every book of the passages into scenes, and prints how well the tags follow the labels.
pub fn run(
    list: &Path,
    folder: &Path,
    embedded: &Path,
    spans: &Path,
    labels: &Path,
    output: &Path,
) -> Result<(), LabError> {
    let vectors = read_vectors(embedded)?;
    let mut sheets = Vec::new();
    for entry in read_json::<Vec<BookEntry>>(list)? {
        let Some(vectors) = vectors.get(&entry.id) else {
            continue;
        };
        let book = load(folder, &entry)?;
        let (passages, impressions) = impressions(&book, &entry.id, vectors)?;
        let sheet = cue_sheet(&book, &passages, &impressions);
        print_lengths(&entry.id, &sheet);
        sheets.push(Cues {
            book: entry.id,
            sheet,
        });
    }
    print_quality(&sheets, &read_lines(spans)?, &read_lines(labels)?);
    write_lines(output, &sheets)
}

/// The passages of a file, by book.
pub fn read_vectors(path: &Path) -> Result<BTreeMap<String, Vec<Embedded>>, LabError> {
    let mut vectors: BTreeMap<String, Vec<Embedded>> = BTreeMap::new();
    for passage in read_lines::<Embedded>(path)? {
        vectors
            .entry(passage.book.clone())
            .or_default()
            .push(passage);
    }
    Ok(vectors)
}

/// The passages of a book and what the app thinks of each one.
///
/// # Errors
///
/// The vectors belong to another version of the passages.
pub fn impressions(
    book: &Book,
    id: &str,
    vectors: &[Embedded],
) -> Result<(Vec<Passage>, Vec<Impression>), LabError> {
    let passages = passages(book);
    let same = |(passage, old): (&Passage, &Embedded)| {
        (passage.section, passage.start, passage.end) == (old.section, old.start, old.end)
    };
    if passages.len() != vectors.len() || !passages.iter().zip(vectors).all(same) {
        return Err(format!("the passages of {id} changed, embed them again").into());
    }
    let impressions = vectors
        .iter()
        .map(|passage| Impression::from_vector(&passage.vector))
        .collect();
    Ok((passages, impressions))
}

/// The scene at the middle of a span.
pub fn scene_at<'a>(sheet: &'a CueSheet, span: &Span) -> Option<&'a Scene> {
    let middle = middle(span);
    let after = sheet
        .scenes
        .partition_point(|scene| (scene.start.section, scene.start.offset) <= middle);
    sheet.scenes.get(after.checked_sub(1)?)
}

/// The section and the character in the middle of a span.
pub fn middle(span: &Span) -> (u32, u32) {
    let offset = span.start.offset.midpoint(span.end.offset);
    (span.start.section, offset)
}

fn print_lengths(book: &str, sheet: &CueSheet) {
    let mut words: Vec<u32> = sheet.scenes.iter().map(|scene| scene.words).collect();
    words.sort_unstable();
    let at = |share: usize| words.get(words.len() * share / 10).copied().unwrap_or(0);
    let peaks = sheet.scenes.iter().filter(|scene| scene.peak.is_some());
    println!(
        "{book}: {} scenes, words {} / {} / {} (10%, half, 90%), {} with a peak",
        words.len(),
        at(1),
        at(5),
        at(9),
        peaks.count()
    );
}

fn print_quality(sheets: &[Cues], spans: &[Span], labels: &[Label]) {
    let pairs: Vec<(&Tags, &Tags)> = spans
        .iter()
        .filter_map(|span| {
            let cues = sheets.iter().find(|cues| cues.book == span.book)?;
            let label = labels.iter().find(|label| label.id == span.id)?;
            Some((&scene_at(&cues.sheet, span)?.tags, &label.tags))
        })
        .collect();
    let print_scale = |name: &str, read: fn(&Tags) -> Option<f32>| {
        let both: Vec<(f32, f32)> = pairs
            .iter()
            .filter_map(|(scene, label)| Some((read(scene)?, read(label)?)))
            .collect();
        println!("{name}: rank correlation {:+.2}", rank_correlation(&both));
    };
    print_scale("mood", |tags| tags.mood.map(f32::from));
    print_scale("energy", |tags| tags.energy.map(f32::from));
    print_scale("tension", |tags| tags.tension.map(f32::from));
    let right = |scene: &Tags, label: &Tags| {
        scene
            .main_function()
            .is_some_and(|function| label.functions.contains_key(&function))
    };
    let hits = pairs.iter().filter(|(scene, label)| right(scene, label));
    println!(
        "main function: right in {} of {} places",
        hits.count(),
        pairs.len()
    );
}

/// The Spearman correlation of pairs of numbers.
fn rank_correlation(pairs: &[(f32, f32)]) -> f64 {
    let one = ranks(&pairs.iter().map(|pair| pair.0).collect::<Vec<_>>());
    let two = ranks(&pairs.iter().map(|pair| pair.1).collect::<Vec<_>>());
    correlation(&one.into_iter().zip(two).collect::<Vec<_>>())
}

/// The rank of each number. Equal numbers share the mean of their ranks.
fn ranks(values: &[f32]) -> Vec<f64> {
    values
        .iter()
        .map(|value| {
            let lower = values.iter().filter(|other| *other < value).count();
            let equal = values.iter().filter(|other| *other == value).count();
            lower as f64 + (equal as f64 + 1.0) / 2.0
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_do_not_depend_on_the_size_of_the_steps() {
        assert_eq!(ranks(&[5.0, 1.0, 5.0]), [2.5, 1.0, 2.5]);
        let same_order = [(1.0, 10.0), (2.0, 11.0), (9.0, 500.0)];
        assert!((rank_correlation(&same_order) - 1.0).abs() < 1e-9);
        let turned = [(1.0, 3.0), (2.0, 2.0), (3.0, 1.0)];
        assert!((rank_correlation(&turned) + 1.0).abs() < 1e-9);
    }
}
