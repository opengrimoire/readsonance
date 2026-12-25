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

/// The most scenes of a sheet that this app accepts. A very long novel has a few hundred.
const MOST_SCENES: usize = 5_000;

impl CueSheet {
    /// Whether a sheet from another device can belong to a book with sections of these lengths: the
    /// scenes are in order, and every place exists.
    pub fn is_sound(&self, lengths: &[u32]) -> bool {
        let place = |place: &Locator| (place.section, place.offset);
        let exists = |place: &Locator| {
            lengths
                .get(place.section as usize)
                .is_some_and(|length| place.offset <= *length)
        };
        let mut before = (0, 0);
        self.scenes.len() <= MOST_SCENES
            && self.scenes.iter().all(|scene| {
                let (start, end) = (place(&scene.start), place(&scene.end));
                let is_after = before <= start && start <= end;
                before = end;
                let has_good_peak = scene.peak.is_none_or(|peak| {
                    start <= place(&peak.at)
                        && place(&peak.at) <= end
                        && peak.words_before <= scene.words
                });
                is_after && exists(&scene.start) && exists(&scene.end) && has_good_peak
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(section: u32, offset: u32) -> Locator {
        Locator {
            section,
            offset,
            context: 0,
        }
    }

    fn scene(start: Locator, end: Locator) -> Scene {
        Scene {
            start,
            end,
            words: 100,
            peak: None,
            tags: Tags::default(),
        }
    }

    #[test]
    fn a_sheet_of_another_book_is_not_sound() {
        let is_sound = |scenes: Vec<Scene>| CueSheet { method: 1, scenes }.is_sound(&[50, 80]);
        let first = scene(at(0, 0), at(0, 50));
        assert!(is_sound(vec![first.clone(), scene(at(1, 0), at(1, 80))]));
        assert!(!is_sound(vec![scene(at(1, 0), at(1, 80)), first.clone()]));
        assert!(!is_sound(vec![scene(at(1, 0), at(1, 81))]));
        assert!(!is_sound(vec![scene(at(2, 0), at(2, 0))]));
        assert!(!is_sound(vec![scene(at(0, 9), at(0, 3))]));
        let peak = Peak {
            at: at(1, 3),
            words_before: 5,
        };
        assert!(!is_sound(vec![Scene {
            peak: Some(peak),
            ..first
        }]));
    }
}
