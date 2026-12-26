//! One vocabulary for scenes and tracks.
//!
//! The lists are closed and have a version. The names are stable, because catalogs, cue sheets and
//! synced records contain them.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Version of the lists below. A change of a list or of the meaning of a tag increases it.
pub const VERSION: u32 = 1;

const DESCRIPTIONS: &str = include_str!("../data/vocabulary-v1.json");

/// A closed list of tags.
pub trait TagList: Copy + Ord + Sized + 'static {
    /// Every value, in a stable order.
    const ALL: &'static [Self];

    /// The stable name in files and messages.
    fn name(self) -> &'static str;

    /// The value with a stable name.
    fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|tag| tag.name() == name)
    }
}

macro_rules! tag_list {
    ($(#[$meta:meta])* $list:ident { $($(#[$tag_meta:meta])* $tag:ident = $name:literal,)+ }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        pub enum $list {
            $($(#[$tag_meta])* #[serde(rename = $name)] $tag,)+
        }

        impl TagList for $list {
            const ALL: &'static [Self] = &[$(Self::$tag),+];

            fn name(self) -> &'static str {
                match self { $(Self::$tag => $name),+ }
            }
        }
    };
}

tag_list! {
    /// What happens in a scene, or what a track is good for.
    Function {
        /// A fight, a duel or a battle.
        Combat = "combat",
        /// A pursuit or an escape.
        Chase = "chase",
        /// A threat is near.
        Danger = "danger",
        /// A secret or something without explanation.
        Mystery = "mystery",
        /// A death, a loss or a goodbye.
        Grief = "grief",
        /// Love or tenderness.
        Romance = "romance",
        /// Amazement.
        Wonder = "wonder",
        /// A victory.
        Triumph = "triumph",
        /// A journey.
        Travel = "travel",
        /// Peace or sleep.
        Rest = "rest",
        /// Ordinary talk, work and home.
        DailyLife = "daily_life",
        /// Something funny.
        Comedy = "comedy",
        /// A wedding, a funeral, a ball or a religious act.
        Ceremony = "ceremony",
    }
}

tag_list! {
    /// Where a scene happens, or the place that a track suggests.
    Setting {
        /// An inn or a tavern.
        Tavern = "tavern",
        /// The streets of a town.
        Town = "town",
        /// A castle or a palace.
        Castle = "castle",
        /// A forest or wild nature.
        Forest = "forest",
        /// The sea, a ship or an island.
        Sea = "sea",
        /// Mountains or cliffs.
        Mountain = "mountain",
        /// A desert.
        Desert = "desert",
        /// Snow or ice.
        Snow = "snow",
        /// Ruins, tombs or caves.
        Ruins = "ruins",
        /// A church or a temple.
        SacredPlace = "sacred_place",
        /// Night.
        Night = "night",
        /// Rain or a storm.
        Rain = "rain",
        /// Machines or laboratories.
        Technology = "technology",
    }
}

tag_list! {
    /// The period or the culture of a book or a track.
    Color {
        /// Knights and villages.
        Medieval = "medieval",
        /// Between the years 1700 and 1900.
        Classical = "classical",
        /// The present time.
        Modern = "modern",
        /// The future.
        Futuristic = "futuristic",
        /// China, Japan or Korea.
        EastAsian = "east_asian",
        /// Vikings and the cold north.
        Nordic = "nordic",
        /// Ireland, Scotland and Celtic legends.
        Celtic = "celtic",
        /// Arabia, Persia or North Africa.
        MiddleEastern = "middle_eastern",
        /// The American frontier.
        WesternFrontier = "western_frontier",
    }
}

tag_list! {
    /// Instruments that stand out in a track.
    Instrument {
        /// String section.
        Strings = "strings",
        /// Solo violin or cello.
        SoloStrings = "solo_strings",
        /// Piano.
        Piano = "piano",
        /// Acoustic guitar or lute.
        AcousticGuitar = "acoustic_guitar",
        /// Electric guitar.
        ElectricGuitar = "electric_guitar",
        /// Harp.
        Harp = "harp",
        /// Flute or whistle.
        Flute = "flute",
        /// Clarinet, oboe or bassoon.
        Woodwinds = "woodwinds",
        /// Trumpets, horns and trombones.
        Brass = "brass",
        /// Choir.
        Choir = "choir",
        /// Organ.
        Organ = "organ",
        /// Drums and percussion.
        Drums = "drums",
        /// Bells, celesta or music box.
        Bells = "bells",
        /// Accordion.
        Accordion = "accordion",
        /// Synthesizer.
        Synthesizer = "synthesizer",
        /// Koto, shakuhachi, erhu or pipa.
        EastAsianTraditional = "east_asian_traditional",
    }
}

/// How a track uses voices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Vocals {
    /// No voices.
    None,
    /// Voices without words, such as a choir.
    Wordless,
    /// Sung words, which distract from reading.
    Lyrics,
    /// Speech, such as an audio drama.
    Speech,
}

/// Where music comes from, as a person says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Style {
    /// Series and films of anime.
    Anime,
    /// Videogames.
    Game,
    /// Music that was made to be in the background.
    Ambient,
}

/// A number is not a valid level.
#[derive(Debug, Error, PartialEq)]
#[error("{value} is not between {min} and {max}")]
pub struct LevelError {
    value: f32,
    min: f32,
    max: f32,
}

macro_rules! level {
    ($(#[$meta:meta])* $level:ident, $min:literal, $max:literal) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Serialize, Deserialize)]
        #[serde(try_from = "f32", into = "f32")]
        pub struct $level(f32);

        impl $level {
            /// The lowest value.
            pub const MIN: f32 = $min;
            /// The highest value.
            pub const MAX: f32 = $max;

            /// Moves any number into the range. A value that is not a number becomes the lowest one.
            pub fn clamped(value: f32) -> Self {
                if value.is_nan() { Self($min) } else { Self(value.clamp($min, $max)) }
            }

            /// The number.
            pub fn get(self) -> f32 {
                self.0
            }
        }

        impl TryFrom<f32> for $level {
            type Error = LevelError;

            fn try_from(value: f32) -> Result<Self, Self::Error> {
                if ($min..=$max).contains(&value) {
                    Ok(Self(value))
                } else {
                    Err(LevelError { value, min: $min, max: $max })
                }
            }
        }

        impl From<$level> for f32 {
            fn from(level: $level) -> Self {
                level.0
            }
        }
    };
}

level! {
    /// From -1 (dark, sad) to 1 (bright, happy).
    Mood, -1.0, 1.0
}

level! {
    /// From 0 (nothing) to 1 (full).
    Amount, 0.0, 1.0
}

/// The tags of a scene or of a track. A dimension without a value is unknown, not neutral.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tags {
    /// From dark to bright.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mood: Option<Mood>,
    /// From still to full of action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub energy: Option<Amount>,
    /// From safe to threatening.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tension: Option<Amount>,
    /// How strongly each function applies.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub functions: BTreeMap<Function, Amount>,
    /// How strongly each setting applies.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub settings: BTreeMap<Setting, Amount>,
    /// How strongly each period or culture applies.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub colors: BTreeMap<Color, Amount>,
}

impl Tags {
    /// The function with the highest weight, if there is one.
    pub fn main_function(&self) -> Option<Function> {
        self.functions
            .iter()
            .max_by(|(_, left), (_, right)| left.get().total_cmp(&right.get()))
            .map(|(function, _)| *function)
    }
}

/// A sentence in each language of the app.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Description {
    /// English.
    pub en: String,
    /// Spanish.
    pub es: String,
}

/// The two ends of a scale.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScaleDescription {
    /// The meaning of the lowest value.
    pub low: Description,
    /// The meaning of the highest value.
    pub high: Description,
}

/// Descriptions of the three scales.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scales {
    /// From dark to bright.
    pub mood: ScaleDescription,
    /// From still to full of action.
    pub energy: ScaleDescription,
    /// From safe to threatening.
    pub tension: ScaleDescription,
}

/// The vocabulary with a description of each tag.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Vocabulary {
    /// Version of the lists.
    pub version: u32,
    /// The three scales.
    pub scales: Scales,
    /// What happens.
    pub functions: BTreeMap<Function, Description>,
    /// Where it happens.
    pub settings: BTreeMap<Setting, Description>,
    /// Period or culture.
    pub colors: BTreeMap<Color, Description>,
    /// Instruments of a track.
    pub instruments: BTreeMap<Instrument, Description>,
}

impl Vocabulary {
    /// The vocabulary of this version.
    pub fn current() -> &'static Self {
        static CURRENT: OnceLock<Vocabulary> = OnceLock::new();
        CURRENT.get_or_init(|| {
            serde_json::from_str(DESCRIPTIONS)
                .expect("the vocabulary in the repository is checked by a test")
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_complete<T: TagList>(descriptions: &BTreeMap<T, Description>) -> bool {
        T::ALL.iter().all(|tag| {
            descriptions
                .get(tag)
                .is_some_and(|text| !text.en.is_empty() && !text.es.is_empty())
        })
    }

    #[test]
    fn every_tag_has_a_description_in_both_languages() {
        let vocabulary = Vocabulary::current();
        assert_eq!(vocabulary.version, VERSION);
        assert!(is_complete(&vocabulary.functions));
        assert!(is_complete(&vocabulary.settings));
        assert!(is_complete(&vocabulary.colors));
        assert!(is_complete(&vocabulary.instruments));
    }

    #[test]
    fn names_are_the_same_in_code_and_in_files() {
        for function in Function::ALL {
            let written = serde_json::to_value(function).unwrap();
            assert_eq!(written, function.name());
            assert_eq!(Function::from_name(function.name()), Some(*function));
        }
        assert_eq!(Setting::from_name("volcano"), None);
    }

    #[test]
    fn levels_reject_values_outside_the_range() {
        assert!(Mood::try_from(-1.0).is_ok());
        assert!(Mood::try_from(1.5).is_err());
        assert!(Amount::try_from(-0.1).is_err());
        assert!(Amount::try_from(f32::NAN).is_err());
        assert_eq!(Amount::clamped(f32::NAN).get(), 0.0);
        assert_eq!(Mood::clamped(7.0).get(), 1.0);
    }

    #[test]
    fn tags_reject_unknown_names_and_bad_numbers() {
        let read = |text: &str| serde_json::from_str::<Tags>(text);
        assert!(read(r#"{"mood":-0.5,"functions":{"combat":1}}"#).is_ok());
        assert!(read(r#"{"functions":{"dance":1}}"#).is_err());
        assert!(read(r#"{"energy":3}"#).is_err());
        assert!(read(r#"{"colour":{}}"#).is_err());
    }

    #[test]
    fn the_main_function_is_the_strongest_one() {
        let tags: Tags =
            serde_json::from_str(r#"{"functions":{"rest":0.2,"travel":0.9,"wonder":0.5}}"#)
                .unwrap();
        assert_eq!(tags.main_function(), Some(Function::Travel));
        assert_eq!(Tags::default().main_function(), None);
    }
}
