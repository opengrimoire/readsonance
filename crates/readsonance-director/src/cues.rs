//! The scenes of the book, with everything that the person says about them.

use readsonance_book::Locator;
use readsonance_music::TagCorrection;
use readsonance_music::catalog::TrackId;
use readsonance_music::vocabulary::Tags;
use readsonance_scenes::{CueSheet, Scene};

use crate::reading::Extent;
use crate::track::Choices;

/// One scene.
#[derive(Clone, Debug)]
pub(crate) struct Cue {
    /// Its first character in the book.
    pub start: u64,
    /// The character after its last one.
    pub end: u64,
    /// The scene, with the tags that the person corrected.
    pub scene: Scene,
    /// What the analysis says about it.
    found: Tags,
    /// What the person says about it, at most once for each part.
    pub said: Vec<TagCorrection>,
    /// The track that the person chose for it.
    pub lock: Option<TrackId>,
}

/// The scenes of the book, as far as they are known.
#[derive(Clone, Debug, Default)]
pub(crate) struct Cues {
    /// The lengths of the sections.
    pub extent: Extent,
    /// The scenes, in the order of the book.
    pub list: Vec<Cue>,
    /// Whether the whole book is analyzed.
    pub complete: bool,
}

impl Cues {
    /// A book without known scenes.
    pub fn new(extent: Extent) -> Self {
        Self {
            extent,
            ..Self::default()
        }
    }

    /// Takes the scenes of an analysis in place of the ones before.
    pub fn learn(&mut self, sheet: CueSheet, complete: bool, choices: &Choices) {
        self.list = sheet
            .scenes
            .into_iter()
            .map(|scene| Cue {
                start: self.extent.at(scene.start),
                end: self.extent.at(scene.end),
                found: scene.tags.clone(),
                scene,
                said: Vec::new(),
                lock: None,
            })
            .collect();
        self.complete = complete;
        self.follow(choices);
    }

    /// Gives each scene what the person chose for it. The first choice wins, if a scene has two.
    pub fn follow(&mut self, choices: &Choices) {
        for cue in &mut self.list {
            cue.said.clear();
            cue.lock = None;
        }
        for (place, track) in &choices.scene_locks {
            if let Some(cue) = self.with(*place) {
                cue.lock.get_or_insert_with(|| track.clone());
            }
        }
        for (place, correction) in &choices.scene_tags {
            if let Some(cue) = self.with(*place)
                && cue.said.iter().all(|old| old.part() != correction.part())
            {
                cue.said.push(correction.clone());
            }
        }
        for cue in &mut self.list {
            cue.scene.tags.clone_from(&cue.found);
            for correction in &cue.said {
                correction.apply(&mut cue.scene.tags);
            }
        }
    }

    /// The scene that contains a place.
    fn with(&mut self, place: Locator) -> Option<&mut Cue> {
        let point = self.extent.at(place);
        let index = self.before(point)?;
        self.list
            .get_mut(index)
            .filter(|cue| (cue.start..cue.end).contains(&point))
    }

    /// The last scene that starts at a point or before it.
    fn before(&self, point: u64) -> Option<usize> {
        self.after(point).checked_sub(1)
    }

    /// The number of the first scene that starts after a point.
    pub fn after(&self, point: u64) -> usize {
        self.list.partition_point(|cue| cue.start <= point)
    }

    /// The scene at a point. In a book that is not analyzed to the end, a point outside of every
    /// scene is unknown. In a complete one it belongs to the nearest scene before it.
    pub fn at(&self, point: u64) -> Option<usize> {
        let index = self
            .before(point)
            .or((!self.list.is_empty()).then_some(0))?;
        let cue = &self.list[index];
        (self.complete || (cue.start..cue.end).contains(&point)).then_some(index)
    }
}
