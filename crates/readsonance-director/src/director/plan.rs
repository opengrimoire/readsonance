//! Says what plays in each scene of the book, without telling the story in advance.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::time::Duration;

use readsonance_book::Locator;
use readsonance_music::TagCorrection;
use readsonance_music::catalog::TrackId;
use readsonance_music::vocabulary::{Amount, Mood, Tags};
use serde::Serialize;

use super::{Director, State};
use crate::Reason;
use crate::choice::{Moment, Situation, choose, rank};
use crate::cues::Cue;
use crate::track::Track;

/// Nothing was heard or skipped before.
static NEVER: BTreeMap<TrackId, Duration> = BTreeMap::new();

/// The music of every scene at one moment.
///
/// A scene after the reading point is ahead. Of such a scene, only its length, its mood, its energy
/// and whether it has music are told.
#[derive(Clone, Debug)]
pub struct Plan {
    pub(super) director: Director,
    pub(super) now: Duration,
}

/// The scenes of a book, in order.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BookPlan {
    /// Whether the whole book is analyzed.
    pub complete: bool,
    /// The number of the scene that the person reads, when it is known.
    pub here: Option<usize>,
    /// The scenes that are known.
    pub scenes: Vec<PlannedScene>,
}

/// What can be told about any scene.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PlannedScene {
    /// Its number of words.
    pub words: u32,
    /// From dark to bright.
    pub mood: Option<Mood>,
    /// From still to full of action.
    pub energy: Option<Amount>,
    /// Whether a track can play in it.
    pub has_music: bool,
    /// Whether the person chose its track.
    pub is_kept: bool,
    /// Where it starts. Nothing, when it is ahead.
    pub start: Option<Locator>,
}

/// One scene that is not ahead.
#[derive(Clone, Debug, PartialEq)]
pub struct ScenePlan<'a> {
    /// Where it starts.
    pub start: Locator,
    /// Where it ends.
    pub end: Locator,
    /// The section and the offset of the middle of its text.
    pub middle: (u32, u32),
    /// Whether the person reads it now.
    pub is_here: bool,
    /// Its tags, with the corrections of the person.
    pub tags: &'a Tags,
    /// The corrections.
    pub said: &'a [TagCorrection],
    /// The track that the person chose for it, also when it cannot play now.
    pub lock: Option<&'a TrackId>,
    /// What plays in it, and why.
    pub track: Option<(TrackId, Vec<Reason>)>,
}

/// A track that can play in a scene.
#[derive(Clone, Debug, PartialEq)]
pub struct PlannedTrack<'a> {
    /// The track.
    pub track: &'a TrackId,
    /// Whether the app would choose it for this scene.
    pub fits: bool,
}

impl Plan {
    pub(super) fn new(director: Director, now: Duration) -> Self {
        Self { director, now }
    }

    /// Every scene that is known.
    pub fn scenes(&self) -> BookPlan {
        let director = &self.director;
        let point = director.reading.point(self.now);
        let any = self.situation(None);
        let tracks: Vec<&Track> = director
            .tracks
            .values()
            .filter(|track| any.is_allowed(track) && any.source(track).is_some())
            .collect();
        let has_music = |cue: &Cue| {
            self.situation(cue.lock.as_ref()).lock().is_some()
                || tracks.iter().any(|track| self.fits(cue, track))
        };
        BookPlan {
            complete: director.cues.complete,
            here: director.scene(self.now),
            scenes: director
                .cues
                .list
                .iter()
                .map(|cue| PlannedScene {
                    words: cue.scene.words,
                    mood: cue.scene.tags.mood,
                    energy: cue.scene.tags.energy,
                    has_music: has_music(cue),
                    is_kept: cue.lock.is_some(),
                    start: point
                        .is_some_and(|point| cue.start <= point)
                        .then_some(cue.scene.start),
                })
                .collect(),
        }
    }

    /// The scene that contains a place. Nothing, when it is ahead or not known.
    pub fn scene(&self, place: Locator) -> Option<ScenePlan<'_>> {
        let index = self.find(place)?;
        let cues = &self.director.cues;
        let cue = &cues.list[index];
        let is_here = self.director.scene(self.now) == Some(index);
        Some(ScenePlan {
            start: cue.scene.start,
            end: cue.scene.end,
            middle: cues.extent.place(cue.start.midpoint(cue.end)),
            is_here,
            tags: &cue.scene.tags,
            said: &cue.said,
            lock: cue.lock.as_ref(),
            track: self.track(cue, is_here),
        })
    }

    /// Every track that the person can choose for the scene that contains a place: first the ones
    /// that the choices for the book allow, and the best fit first. Nothing, when the scene is ahead
    /// or not known.
    pub fn tracks(&self, place: Locator) -> Option<Vec<PlannedTrack<'_>>> {
        let director = &self.director;
        let cue = &director.cues.list[self.find(place)?];
        let situation = self.situation(None);
        let moment = Moment::only(&cue.scene.tags);
        let mut tracks: Vec<_> = director
            .tracks
            .values()
            .filter(|track| {
                situation.source(track).is_some() && !director.choices.blocked.contains(&track.id)
            })
            .map(|track| {
                let (rank, _) = rank(&moment, &track.tags, &director.config);
                (situation.is_allowed(track), rank, track)
            })
            .collect();
        tracks.sort_by(
            |(allowed, rank, track), (other_allowed, other_rank, other)| {
                Reverse(allowed)
                    .cmp(&Reverse(other_allowed))
                    .then(other_rank.total_cmp(rank))
                    .then(track.id.cmp(&other.id))
            },
        );
        let tracks = tracks
            .into_iter()
            .map(|(is_allowed, rank, track)| PlannedTrack {
                track: &track.id,
                fits: is_allowed && rank >= director.config.least_rank,
            });
        Some(tracks.collect())
    }

    /// The number of the scene that contains a place, unless it is ahead.
    fn find(&self, place: Locator) -> Option<usize> {
        let director = &self.director;
        let index = director.cues.at(director.cues.extent.at(place))?;
        let point = director.reading.point(self.now)?;
        (director.cues.list[index].start <= point).then_some(index)
    }

    /// What plays in a scene: the truth for the scene of this moment, and otherwise what would be
    /// chosen if the person came there with rested ears.
    fn track(&self, cue: &Cue, is_here: bool) -> Option<(TrackId, Vec<Reason>)> {
        let choice = match &self.director.state {
            State::Playing(play) | State::Paused(play) if is_here => {
                return Some((play.track.clone(), play.reasons.clone()));
            }
            State::Planned(_) if is_here => self.director.decide(self.now, None).ok(),
            _ => choose(
                &self.situation(cue.lock.as_ref()),
                &Moment {
                    theme: self.director.known_leader(cue.leader, self.now),
                    ..Moment::only(&cue.scene.tags)
                },
            ),
        };
        choice.map(|choice| (choice.track, choice.reasons))
    }

    fn fits(&self, cue: &Cue, track: &Track) -> bool {
        let config = &self.director.config;
        rank(&Moment::only(&cue.scene.tags), &track.tags, config).0 >= config.least_rank
    }

    /// A situation in which every track has rested.
    pub(super) fn situation<'a>(&'a self, scene_lock: Option<&'a TrackId>) -> Situation<'a> {
        Situation {
            scene_lock,
            heard: &NEVER,
            skipped: &NEVER,
            theme_time: Duration::MAX,
            ..self.director.situation(self.now, None, None)
        }
    }
}
