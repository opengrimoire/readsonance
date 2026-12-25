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

/// Chooses `count` places at random, the same number in each book, and two tracks for each one. A
/// track is used only once.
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
            let found = describe(&track.windows, &track.signal);
            matches!(found.vocals, Vocals::None | Vocals::Wordless)
                .then_some((track.id, found.tags))
        })
        .collect();
    let names: BTreeSet<String> = scenes.iter().map(|scene| scene.source.clone()).collect();
    let per_book = count.div_ceil(names.len().max(1));
    let mut used = BTreeSet::new();
    let mut pairs = Vec::new();
    for name in names {
        for scene in scenes
            .iter()
            .filter(|scene| scene.source == name)
            .take(per_book)
        {
            pairs.push(Pair {
                scene: best(&scene.scene, &tracks, &mut used)?,
                whole: best(&scene.book, &tracks, &mut used)?,
                scene_first: random.below(2) == 0,
                span: scene.span.clone(),
                book: name.clone(),
                tags: scene.scene.clone(),
            });
        }
    }
    write_lines(output, &pairs)?;
    println!("{} scenes, {} tracks", pairs.len(), tracks.len());
    Ok(())
}

/// The track with the highest score among those that nobody used, which becomes used.
fn best(
    wanted: &Tags,
    tracks: &[(String, Tags)],
    used: &mut BTreeSet<String>,
) -> Result<String, LabError> {
    let weights = Weights::default();
    let id = tracks
        .iter()
        .filter(|(id, _)| !used.contains(id))
        .map(|(id, tags)| (id, fit(wanted, tags, &weights).score))
        .max_by(|left, right| left.1.total_cmp(&right.1))
        .map(|(id, _)| id.clone())
        .ok_or("there are not enough tracks")?;
    used.insert(id.clone());
    Ok(id)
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
        assert_eq!(best(&wanted, &tracks, &mut used).unwrap(), "dark");
        assert_eq!(best(&wanted, &tracks, &mut used).unwrap(), "bright");
        assert!(best(&wanted, &tracks, &mut used).is_err());
    }
}
