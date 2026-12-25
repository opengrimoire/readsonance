use std::collections::BTreeSet;
use std::path::Path;
use std::sync::OnceLock;

use readsonance_models::{AudioEncoder, Heads, ModelError, normalize};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::Tag;
use crate::sound::{Signal, SoundError, listen};
use crate::vocabulary::{Instrument, TagList, Tags, Vocals};

const HEADS: &str = include_str!("../data/track-heads-v1.json");
const WEIGHTS: &[u8] = include_bytes!("../data/track-heads-v1.bin");

/// Parts of a track that the model hears. More parts were not better in the lab.
pub const WINDOWS: usize = 3;
/// A function with less weight is left out.
const LEAST_FUNCTION: f32 = 0.1;
/// An instrument with less weight is left out. About 7 of 10 above it are right.
const LEAST_INSTRUMENT: f32 = 0.4;

/// What one head says about a track.
#[derive(Clone, Copy)]
enum Finding {
    Tag(Tag),
    Instrument(Instrument),
    /// Above 0 when somebody sings words or speaks.
    Voice,
    /// Above 0 when a voice is speech and not a song.
    Speech,
}

impl Finding {
    fn from_name(name: &str) -> Option<Self> {
        match name.split_once('.') {
            Some(("instruments", name)) => Instrument::from_name(name).map(Self::Instrument),
            Some(("vocals", "voice")) => Some(Self::Voice),
            Some(("vocals", "speech")) => Some(Self::Speech),
            _ => Tag::from_name(name).map(Self::Tag),
        }
    }
}

/// What the app hears in a track.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrackTags {
    /// The tags that a scene also has. Places and periods are not heard, so they stay empty.
    pub tags: Tags,
    /// Instruments that stand out.
    pub instruments: BTreeSet<Instrument>,
    /// Whether somebody sings or speaks. A choir without words counts as no voice.
    pub vocals: Vocals,
}

/// A track that the app has heard.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrackAnalysis {
    /// Version of the method.
    pub method: u32,
    /// Length in seconds.
    pub seconds: f64,
    /// Loudness, peaks and other measures of the whole track.
    pub signal: Signal,
    /// What the track is like.
    pub heard: TrackTags,
}

/// A track cannot be analyzed.
#[derive(Debug, Error)]
pub enum AnalysisError {
    /// The file has no sound that the app can decode.
    #[error(transparent)]
    Sound(#[from] SoundError),
    /// The audio model failed.
    #[error(transparent)]
    Model(#[from] ModelError),
}

fn heads() -> &'static Heads<Finding> {
    static LOADED: OnceLock<Heads<Finding>> = OnceLock::new();
    LOADED.get_or_init(|| {
        Heads::read(HEADS, WEIGHTS, Finding::from_name)
            .expect("the heads in the repository are checked by a test")
    })
}

/// Version of the method. An analysis of another version must be made again.
pub fn method() -> u32 {
    heads().version()
}

/// Hears a file and describes it. This takes a few seconds.
///
/// # Errors
///
/// The file cannot be decoded, or the model fails.
pub fn analyze(path: &Path, encoder: &mut AudioEncoder) -> Result<TrackAnalysis, AnalysisError> {
    let listening = listen(path, WINDOWS)?;
    let vectors: Vec<Vec<f32>> = listening
        .windows
        .iter()
        .map(|window| encoder.encode(window))
        .collect::<Result<_, _>>()?;
    Ok(TrackAnalysis {
        method: method(),
        seconds: listening.seconds,
        heard: describe(&vectors, &listening.signal),
        signal: listening.signal,
    })
}

/// Describes a track from the vectors of its windows, which the caller may have kept.
pub fn describe(windows: &[Vec<f32>], signal: &Signal) -> TrackTags {
    let mut track = TrackTags {
        tags: Tags::default(),
        instruments: BTreeSet::new(),
        vocals: Vocals::None,
    };
    let Some(first) = windows.first() else {
        return track;
    };
    let mut input = vec![0.0; first.len()];
    for window in windows {
        for (sum, value) in input.iter_mut().zip(window) {
            *sum += value;
        }
    }
    normalize(&mut input);
    input.extend([signal.brightness, signal.mode]);
    let (mut voice, mut speech) = (false, false);
    for (finding, value) in heads().names().zip(heads().apply(&input)) {
        match finding {
            Finding::Tag(Tag::Function(_)) if value < LEAST_FUNCTION => {}
            Finding::Tag(tag) => track.tags.set(tag, value),
            Finding::Instrument(instrument) if value >= LEAST_INSTRUMENT => {
                track.instruments.insert(instrument);
            }
            Finding::Instrument(_) => {}
            Finding::Voice => voice = value > 0.0,
            Finding::Speech => speech = value > 0.0,
        }
    }
    track.vocals = match (voice, speech) {
        (false, _) => Vocals::None,
        (true, false) => Vocals::Lyrics,
        (true, true) => Vocals::Speech,
    };
    track
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_heads_in_the_repository_are_valid_and_cover_the_scales() {
        let names: Vec<Finding> = heads().names().collect();
        for tag in [Tag::Mood, Tag::Energy, Tag::Tension] {
            assert!(
                names
                    .iter()
                    .any(|name| matches!(name, Finding::Tag(found) if *found == tag))
            );
        }
        assert!(names.iter().any(|name| matches!(name, Finding::Voice)));
    }

    #[test]
    fn a_track_without_windows_has_no_tags() {
        let signal = Signal {
            loudness: -20.0,
            dynamics: 10.0,
            activity: 1.0,
            brightness: 3.0,
            mode: 0.0,
            curve: Vec::new(),
            peak: 0.5,
        };
        assert_eq!(describe(&[], &signal).tags, Tags::default());
    }
}
