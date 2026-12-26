use std::collections::BTreeSet;
use std::sync::OnceLock;

use readsonance_models::{Heads, normalize};
use serde::{Deserialize, Serialize};

use crate::Tag;
use crate::sound::Signal;
use crate::vocabulary::{Instrument, TagList, Tags, Vocals};

const HEADS: &str = include_str!("../data/track-heads-v1.json");
const WEIGHTS: &[u8] = include_bytes!("../data/track-heads-v1.bin");

/// Version of the way to hear a track: the model, the windows and the measures. An analysis of
/// another version must be made again. The heads have their own version, which needs no new
/// analysis, because the tags are never stored.
pub const METHOD: u32 = 2;
/// Parts of a track that the model hears. More parts were not better in the lab.
pub const WINDOWS: usize = 3;
/// A function with less weight is left out.
const LEAST_FUNCTION: f32 = 0.1;
/// The measures that the heads take after the vector: brightness and mode.
const MEASURES: usize = 2;
/// An instrument with less weight is left out. About 7 of 10 above it are right.
const LEAST_INSTRUMENT: f32 = 0.4;

/// A voice that is stronger than this is a song even in a soundtrack. The lead of an old videogame
/// sounds a little like a voice: in the open tracks, 41 of 467 without a voice are above 0, and most
/// of them are below this.
const CLEAR_VOICE: f32 = 0.06;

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

/// What the app keeps of a track that it heard. It is enough to describe the track again with newer
/// heads.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackAnalysis {
    /// Length in seconds.
    pub seconds: f64,
    /// How loud the whole track feels, in LUFS (EBU R 128).
    pub volume: f32,
    /// Peaks and other measures of the whole track.
    pub signal: Signal,
    /// The direction of the vectors of its windows.
    pub vector: SoundVector,
}

impl TrackAnalysis {
    /// Describes the track. `words` is what its title and its album say about the voice.
    pub fn describe(&self, words: Option<Vocals>) -> TrackTags {
        describe_vector(self.vector.0.clone(), &self.signal, words)
    }
}

/// The sum of the vectors that the model gave for the windows of a track, with length 1.
#[derive(Clone, Debug, PartialEq)]
pub struct SoundVector(Vec<f32>);

impl SoundVector {
    /// Joins the vectors of the windows. A track needs at least one.
    pub fn from_windows(windows: &[Vec<f32>]) -> Option<Self> {
        let mut sum = vec![0.0; windows.first()?.len()];
        for window in windows {
            for (sum, value) in sum.iter_mut().zip(window) {
                *sum += value;
            }
        }
        normalize(&mut sum);
        (sum.len() == vector_length()).then_some(Self(sum))
    }

    /// The vector in the form that [`SoundVector::from_bytes`] reads. Two bytes for each number are
    /// enough, because every number is between -1 and 1.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.0
            .iter()
            .flat_map(|value| ((value * f32::from(i16::MAX)).round() as i16).to_le_bytes())
            .collect()
    }

    /// Reads a stored vector. The result is `None` when the bytes are not one.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let (values, rest) = bytes.as_chunks();
        let values: Vec<f32> = values
            .iter()
            .map(|value| f32::from(i16::from_le_bytes(*value)) / f32::from(i16::MAX))
            .collect();
        (rest.is_empty() && values.len() == vector_length()).then_some(Self(values))
    }
}

fn heads() -> &'static Heads<Finding> {
    static LOADED: OnceLock<Heads<Finding>> = OnceLock::new();
    LOADED.get_or_init(|| {
        Heads::read(HEADS, WEIGHTS, Finding::from_name)
            .expect("the heads in the repository are checked by a test")
    })
}

/// The numbers in a vector of the model. The heads also take two measures.
fn vector_length() -> usize {
    heads().inputs() - MEASURES
}

/// Describes a track from the vectors of its windows, which the caller may have kept. `words` is what
/// its title and its album say about the voice.
pub fn describe(windows: &[Vec<f32>], signal: &Signal, words: Option<Vocals>) -> TrackTags {
    let vector = SoundVector::from_windows(windows).map_or_else(Vec::new, |vector| vector.0);
    describe_vector(vector, signal, words)
}

fn describe_vector(mut input: Vec<f32>, signal: &Signal, words: Option<Vocals>) -> TrackTags {
    let mut track = TrackTags {
        tags: Tags::default(),
        instruments: BTreeSet::new(),
        vocals: words.unwrap_or(Vocals::None),
    };
    if input.is_empty() {
        return track;
    }
    input.extend([signal.brightness, signal.mode]);
    let (mut voice, mut speech) = (0.0, 0.0);
    for (finding, value) in heads().names().zip(heads().apply(&input)) {
        match finding {
            Finding::Tag(Tag::Function(_)) if value < LEAST_FUNCTION => {}
            Finding::Tag(tag) => track.tags.set(tag, value),
            Finding::Instrument(instrument) if value >= LEAST_INSTRUMENT => {
                track.instruments.insert(instrument);
            }
            Finding::Instrument(_) => {}
            Finding::Voice => voice = value,
            Finding::Speech => speech = value,
        }
    }
    track.vocals = heard_vocals(voice, speech, words);
    track
}

/// Joins what the app hears with what the words say. A word for a song is clear, and a word for a
/// soundtrack is only a hint, because a soundtrack can have songs.
fn heard_vocals(voice: f32, speech: f32, words: Option<Vocals>) -> Vocals {
    let limit = match words {
        None => 0.0,
        Some(Vocals::None) => CLEAR_VOICE,
        Some(words) => return words,
    };
    if voice <= limit {
        Vocals::None
    } else if speech > 0.0 {
        Vocals::Speech
    } else {
        Vocals::Lyrics
    }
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
    fn a_stored_vector_gives_the_same_description() {
        let window: Vec<f32> = (0..vector_length())
            .map(|index| (index as f32 * 0.7).sin())
            .collect();
        let vector = SoundVector::from_windows(&[window.clone(), window]).unwrap();
        let bytes = vector.to_bytes();
        let stored = SoundVector::from_bytes(&bytes).unwrap();
        for (one, other) in vector.0.iter().zip(&stored.0) {
            assert!((one - other).abs() < 1e-4);
        }
        assert_eq!(SoundVector::from_bytes(&bytes[2..]), None);
        assert_eq!(SoundVector::from_bytes(&bytes[1..]), None);
        assert_eq!(SoundVector::from_windows(&[]), None);
        assert_eq!(SoundVector::from_windows(&[vec![1.0]]), None);
    }

    #[test]
    fn words_move_the_limit_of_a_voice() {
        for (voice, speech, words, expected) in [
            (0.03, -0.1, None, Vocals::Lyrics),
            (0.03, 0.1, None, Vocals::Speech),
            (0.03, -0.1, Some(Vocals::None), Vocals::None),
            (0.2, -0.1, Some(Vocals::None), Vocals::Lyrics),
            (-0.2, -0.1, Some(Vocals::Lyrics), Vocals::Lyrics),
            (-0.2, 0.1, None, Vocals::None),
        ] {
            assert_eq!(heard_vocals(voice, speech, words), expected);
        }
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
        assert_eq!(describe(&[], &signal, None).tags, Tags::default());
    }
}
