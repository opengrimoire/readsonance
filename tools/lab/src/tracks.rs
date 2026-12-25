//! Reference tags of music with an open license, translated from the words of its artists.
//!
//! The rules are fixed before any audio is analyzed. The title is left out on purpose, because the
//! analysis reads it as one of its signals.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

use readsonance_music::vocabulary::{Amount, Function, Instrument, Mood, TagList, Tags};
use serde::{Deserialize, Serialize};

use crate::files::{LabError, read_json, read_lines, write_lines};
use crate::random::Random;

const TRACKS_PER_FUNCTION: usize = 6;
/// Most of a function from the smaller collection, so that both artists are in both halves.
const SECOND_ARTIST_TRACKS: usize = 2;
/// Most training tracks with the same main function.
const TRAINING_TRACKS: usize = 45;
const SECONDS: std::ops::RangeInclusive<u32> = 45..=480;
const SEED: u64 = 20_261_224;

/// What a track may be used for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackSplit {
    /// Compare methods and choose numbers.
    Development,
    /// Only teaches the light classifier.
    Training,
    /// Only for the gate.
    Gate,
}

/// A track as its artist describes it.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    id: String,
    artist: String,
    title: String,
    genre: String,
    audio: String,
    license: String,
    seconds: u32,
    feels: Vec<String>,
    description: String,
    #[serde(default)]
    instruments: Vec<String>,
}

/// A track of the lab, without the words of the artist.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Track {
    /// Its own ID.
    pub id: String,
    /// Who made it.
    pub artist: String,
    /// Title.
    pub title: String,
    /// Genre that the artist gives, or an empty text.
    pub genre: String,
    /// Address of the file.
    pub audio: String,
    /// License, checked at the source.
    pub license: String,
    /// Length.
    pub seconds: u32,
    /// What it may be used for.
    pub split: TrackSplit,
    /// Hash of the file that was measured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// Tags from the words of the artist.
    pub reference: Tags,
    /// Instruments that the artist lists. Only training tracks have them.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub instruments: BTreeSet<Instrument>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct WordRule {
    words: Vec<String>,
    tags: Tags,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rules {
    minimum_function: f32,
    feels: BTreeMap<String, Tags>,
    words: Vec<WordRule>,
    instruments: BTreeMap<Instrument, Vec<String>>,
}

fn mean(values: impl Iterator<Item = f32>) -> Option<f32> {
    let values: Vec<f32> = values.collect();
    let count = u16::try_from(values.len())
        .ok()
        .filter(|count| *count > 0)?;
    Some(values.iter().sum::<f32>() / f32::from(count))
}

fn sum_tags<T: TagList>(
    matched: &[&Tags],
    list: impl Fn(&Tags) -> &BTreeMap<T, Amount>,
    minimum: f32,
) -> BTreeMap<T, Amount> {
    let mut sums: BTreeMap<T, f32> = BTreeMap::new();
    for tags in matched {
        for (tag, amount) in list(tags) {
            *sums.entry(*tag).or_default() += amount.get();
        }
    }
    sums.into_iter()
        .filter(|(_, sum)| *sum >= minimum)
        .map(|(tag, sum)| (tag, Amount::clamped(sum)))
        .collect()
}

impl Rules {
    fn instruments(&self, listed: &[String]) -> BTreeSet<Instrument> {
        self.instruments
            .iter()
            .filter(|(_, names)| names.iter().any(|name| listed.contains(name)))
            .map(|(instrument, _)| *instrument)
            .collect()
    }

    fn apply(&self, feels: &[String], description: &str) -> Tags {
        let lower = description.to_lowercase();
        let words: HashSet<&str> = lower
            .split(|c: char| !c.is_alphanumeric() && c != '-')
            .collect();
        let from_words = self
            .words
            .iter()
            .filter(|rule| rule.words.iter().any(|word| words.contains(word.as_str())))
            .map(|rule| &rule.tags);
        // An artist without a list of feelings uses the same words in the description.
        let matched: Vec<&Tags> = self
            .feels
            .iter()
            .filter(|(feel, _)| {
                feels.contains(feel) || words.contains(feel.to_lowercase().as_str())
            })
            .map(|(_, tags)| tags)
            .chain(from_words)
            .collect();
        let average =
            |level: fn(&Tags) -> Option<f32>| mean(matched.iter().filter_map(|t| level(t)));
        Tags {
            mood: average(|t| t.mood.map(Mood::get)).map(Mood::clamped),
            energy: average(|t| t.energy.map(Amount::get)).map(Amount::clamped),
            tension: average(|t| t.tension.map(Amount::get)).map(Amount::clamped),
            functions: sum_tags(&matched, |t| &t.functions, self.minimum_function),
            settings: sum_tags(&matched, |t| &t.settings, self.minimum_function),
            colors: sum_tags(&matched, |t| &t.colors, self.minimum_function),
        }
    }
}

/// The sources with a known value for each scale, in a random order.
fn candidates(
    sources: &Path,
    rules: &Rules,
    stream: &str,
) -> Result<Vec<(Source, Tags)>, LabError> {
    let mut candidates: Vec<(Source, Tags)> = read_lines::<Source>(sources)?
        .into_iter()
        .filter(|source| SECONDS.contains(&source.seconds))
        .map(|source| {
            let tags = rules.apply(&source.feels, &source.description);
            (source, tags)
        })
        .filter(|(_, tags)| tags.mood.is_some() && tags.energy.is_some() && tags.tension.is_some())
        .collect();
    let mut random = Random::new(SEED, stream);
    for last in (1..candidates.len()).rev() {
        candidates.swap(last, random.below(last + 1));
    }
    Ok(candidates)
}

impl Track {
    fn new(source: &Source, tags: &Tags, split: TrackSplit) -> Self {
        Self {
            id: source.id.clone(),
            artist: source.artist.clone(),
            title: source.title.clone(),
            genre: source.genre.clone(),
            audio: source.audio.clone(),
            license: source.license.clone(),
            seconds: source.seconds,
            split,
            sha256: None,
            reference: tags.clone(),
            instruments: BTreeSet::new(),
        }
    }
}

/// Chooses more tracks that teach the light classifier. None of them is in the list of [`choose`].
pub fn training(
    sources: &Path,
    rules: &Path,
    tracks: &Path,
    output: &Path,
) -> Result<(), LabError> {
    let rules: Rules = read_json(rules)?;
    let taken: Vec<Track> = read_lines(tracks)?;
    let is_taken = |source: &Source| {
        taken
            .iter()
            .any(|track| track.id == source.id || track.audio == source.audio)
    };
    let mut counts: BTreeMap<Option<Function>, usize> = BTreeMap::new();
    let mut chosen = Vec::new();
    for (source, tags) in candidates(sources, &rules, "training tracks")? {
        let count = counts.entry(tags.main_function()).or_default();
        if is_taken(&source) || *count >= TRAINING_TRACKS {
            continue;
        }
        *count += 1;
        let mut track = Track::new(&source, &tags, TrackSplit::Training);
        track.instruments = rules.instruments(&source.instruments);
        chosen.push(track);
    }
    for (function, count) in counts {
        println!(
            "{}: {count} tracks",
            function.map_or("none", Function::name)
        );
    }
    println!("{} tracks", chosen.len());
    write_lines(output, &chosen)
}
/// Chooses a similar number of tracks for each function, and puts half of each in the gate.
pub fn choose(sources: &Path, rules: &Path, output: &Path) -> Result<(), LabError> {
    let rules: Rules = read_json(rules)?;
    let candidates = candidates(sources, &rules, "tracks")?;
    let main_artist = candidates
        .first()
        .map(|_| most_common_artist(&candidates))
        .ok_or("there are no candidates")?;

    let mut tracks = Vec::new();
    for function in Function::ALL {
        let (first, second): (Vec<_>, Vec<_>) = candidates
            .iter()
            .filter(|(_, tags)| tags.main_function() == Some(*function))
            .partition(|(source, _)| source.artist == main_artist);
        let chosen: Vec<_> = second
            .into_iter()
            .take(SECOND_ARTIST_TRACKS)
            .chain(first)
            .take(TRACKS_PER_FUNCTION)
            .collect();
        println!("{}: {} tracks", function.name(), chosen.len());
        for (index, (source, tags)) in chosen.into_iter().enumerate() {
            let split = if index % 2 == 0 {
                TrackSplit::Development
            } else {
                TrackSplit::Gate
            };
            tracks.push(Track::new(source, tags, split));
        }
    }
    write_lines(output, &tracks)
}

fn most_common_artist(candidates: &[(Source, Tags)]) -> String {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for (source, _) in candidates {
        *counts.entry(&source.artist).or_default() += 1;
    }
    counts
        .into_iter()
        .max_by_key(|(_, count)| *count)
        .map(|(artist, _)| artist.to_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_add_functions_and_average_the_levels() {
        let rules: Rules = serde_json::from_str(include_str!("../data/music-rules.json")).unwrap();
        let feels = ["Dark".to_owned(), "Somber".to_owned()];
        let tags = rules.apply(&feels, "A funeral, by the sea.");
        assert_eq!(tags.main_function(), Some(Function::Ceremony));
        assert!(tags.functions.contains_key(&Function::Grief));
        assert!(!tags.functions.contains_key(&Function::Danger));
        assert!((tags.mood.unwrap().get() + 0.725).abs() < 1e-6);
        assert_eq!(tags.settings.len(), 1);
    }
}
