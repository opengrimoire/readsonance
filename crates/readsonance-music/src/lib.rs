//! Defines the shared vocabulary, the catalog and the analysis of music.

mod analysis;
pub mod catalog;
pub mod sound;
mod tag;
pub mod vocabulary;

pub use analysis::{AnalysisError, TrackAnalysis, TrackTags, WINDOWS, analyze, describe, method};
pub use tag::Tag;
