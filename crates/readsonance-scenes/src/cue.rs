use readsonance_book::Locator;
use readsonance_music::vocabulary::Tags;
use serde::{Deserialize, Serialize};

/// The scenes of a book in reading order, without any text of it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CueSheet {
    /// Version of the method that made it.
    pub method: u32,
    /// The scenes. Each one ends before the next one starts.
    pub scenes: Vec<Scene>,
}

/// Where a scene is and what it is like.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    /// The first character.
    pub start: Locator,
    /// The place after the last character.
    pub end: Locator,
    /// Length in words, to estimate the time that it takes to read.
    pub words: u32,
    /// Where the most intense part starts, if one stands out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peak: Option<Peak>,
    /// What the scene is like.
    pub tags: Tags,
}

/// The most intense part of a scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Peak {
    /// Where it starts.
    pub at: Locator,
    /// Words of the scene before it.
    pub words_before: u32,
}
