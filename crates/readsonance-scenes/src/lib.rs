//! Splits a book into scenes and tags them from their text.
//!
//! The steps are [`passages`], one [`impression`] for each of them, and [`cue_sheet`]. The second
//! step is slow, so the caller decides when to do it and can keep the results.

mod analysis;
mod characters;
mod cue;
#[cfg(test)]
mod fixture;
mod passages;
mod split;

pub use analysis::{Impression, cue_sheet, impression, method, summary};
pub use characters::{
    Character, Mention, Place, Role, Spelling, character_at, characters, joined, leader,
};
pub use cue::{CueSheet, Peak, Scene};
pub use passages::{Passage, passages};
