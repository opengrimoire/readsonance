//! Defines the shared vocabulary, the catalog and the analysis of music.

mod analysis;
pub mod catalog;
mod correction;
pub mod folder;
mod labels;
pub mod sound;
pub mod storage;
mod tag;
pub mod vocabulary;
mod words;

pub use analysis::{METHOD, SoundVector, TrackAnalysis, TrackTags, WINDOWS, describe};
pub use correction::{TagCorrection, TagPart};
pub use labels::Labels;
pub use tag::Tag;
pub use words::{Guess, guess, is_soundtrack_of, name_key, soundtrack_name, usual_levels};
