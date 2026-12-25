//! Chooses two tracks for the same scene, so a person can say which one fits better.

use std::collections::BTreeSet;
use std::path::Path;

use readsonance_director::{Weights, fit};
use readsonance_music::describe;
use readsonance_music::vocabulary::{Tags, Vocals};
use serde::Serialize;

use crate::books::Split;
use crate::files::{LabError, read_lines, write_lines};
use crate::listen::Heard;
use crate::matching::read_scenes;
use crate::random::Random;

const SEED: u64 = 1;
/// Shorter files are jingles, and longer ones are often albums in one file.
const SECONDS: std::ops::RangeInclusive<f64> = 60.0..=600.0;

#[derive(Debug, Serialize)]
struct Pair {
    span: String,
    book: String,
    /// What the method says about the scene.
    tags: Tags,
    /// The best track for the scene.
    scene: String,
    /// The best track for the mood of the whole book.
    whole: String,
    /// Whether the page shows the track of the scene first.
    scene_first: bool,
}

/// Chooses `count` places at random, the same number in each book, and two tracks for each one.
///
/// Both ways choose from the same tracks, which no earlier pair used. When they choose the same one,
/// there is nothing to compare, so the place is only counted.
pub fn run(
    data: &Path,
    books: &Path,
    passages: &Path,
    heard: &Path,
    count: usize,
    output: &Path,
) -> Result<(), LabError> {
    let mut scenes = read_scenes(Split::Development, data, books, passages)?;
    let mut random = Random::new(SEED, "pairs");
    for index in (1..scenes.len()).rev() {
        scenes.swap(index, random.below(index + 1));
    }
    let tracks: Vec<(String, Tags)> = read_lines::<Heard>(heard)?
        .into_iter()
        .filter(|track| SECONDS.contains(&track.seconds))
        .filter_map(|track| {
            let found = describe(&track.windows, &track.signal, None);
            matches!(found.vocals, Vocals::None | Vocals::Wordless)
                .then_some((track.id, found.tags))
        })
        .collect();
    let names: BTreeSet<String> = scenes.iter().map(|scene| scene.source.clone()).collect();
    let per_book = count.div_ceil(names.len().max(1));
    let mut used = BTreeSet::new();
    let mut pairs = Vec::new();
    let mut equal = 0;
    for name in names {
        let mut missing = per_book;
        for scene in scenes.iter().filter(|scene| scene.source == name) {
            if missing == 0 {
                break;
            }
            let by_scene = best(&scene.scene, &tracks, &used)?;
            let by_book = best(&scene.book, &tracks, &used)?;
            if by_scene == by_book {
                equal += 1;
                continue;
            }
            used.extend([by_scene.clone(), by_book.clone()]);
            missing -= 1;
            pairs.push(Pair {
                scene: by_scene,
                whole: by_book,
                scene_first: random.below(2) == 0,
                span: scene.span.clone(),
                book: name.clone(),
                tags: scene.scene.clone(),
            });
        }
    }
    write_lines(output, &pairs)?;
    println!(
        "{} scenes, {equal} more with the same track for both, {} tracks",
        pairs.len(),
        tracks.len()
    );
    Ok(())
}

/// The track with the highest score among those that nobody used.
fn best(
    wanted: &Tags,
    tracks: &[(String, Tags)],
    used: &BTreeSet<String>,
) -> Result<String, LabError> {
    let weights = Weights::default();
    tracks
        .iter()
        .filter(|(id, _)| !used.contains(id))
        .map(|(id, tags)| (id, fit(wanted, tags, &weights).score))
        .max_by(|left, right| left.1.total_cmp(&right.1))
        .map(|(id, _)| id.clone())
        .ok_or_else(|| "there are not enough tracks".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_track_is_chosen_once() {
        let tags = |mood| serde_json::from_str(&format!(r#"{{"mood":{mood}}}"#)).unwrap();
        let tracks = [
            ("dark".to_owned(), tags(-0.8)),
            ("bright".to_owned(), tags(0.8)),
        ];
        let mut used = BTreeSet::new();
        let wanted: Tags = tags(-0.7);
        for expected in ["dark", "bright"] {
            assert_eq!(best(&wanted, &tracks, &used).unwrap(), expected);
            used.insert(expected.to_owned());
        }
        assert!(best(&wanted, &tracks, &used).is_err());
    }
}
