//! The themes of the characters: which tracks they have and when they can start.

use std::sync::Arc;
use std::time::Duration;

use readsonance_music::catalog::TrackId;
use readsonance_scenes::{Character, Place, character_at};

use super::{Director, Play, Sound, State};
use crate::choice::Reason;
use crate::themes::{Origin, Theme, Themes, Version};
use crate::track::Track;

/// What the director knows about the characters.
#[derive(Clone, Debug, Default)]
pub(super) struct Cast {
    pub themes: Arc<Themes>,
    /// The suggested themes that somebody heard in this book. They do not change any more, also
    /// when the analysis finds more scenes.
    kept: Vec<(Place, Vec<TrackId>)>,
    /// The character whom the reader is with.
    visit: Option<Visit>,
    /// How long music sounded, without the track of this moment.
    music: Duration,
    /// The part of it that was a track of a theme.
    themed: Duration,
}

/// Some scenes in a row with a character. It starts when they lead one, and ends at a scene without
/// them or when somebody else leads.
#[derive(Clone, Copy, Debug)]
struct Visit {
    character: usize,
    since: Duration,
}

impl Cast {
    /// Adds the time of a play that ends.
    pub fn count(&mut self, track: &TrackId, time: Duration) {
        self.music += time;
        if self.themes.owner(track).is_some() {
            self.themed += time;
        }
    }

    /// Keeps a suggested theme when the person hears it, because they start to know it.
    pub fn keep(&mut self, play: &Play, characters: &[Character]) {
        if !matches!(
            play.reasons.first(),
            Some(Reason::Theme(_) | Reason::Listen)
        ) {
            return;
        }
        let owner = self.themes.owner(&play.track);
        let Some(theme) = owner.and_then(|character| self.themes.of(character)) else {
            return;
        };
        if theme.origin == Origin::Suggested
            && let Some(place) = first_place(characters, theme.character)
        {
            let theme = (place, theme.tracks.clone());
            if !self.kept.contains(&theme) {
                self.kept.push(theme);
            }
        }
    }

    /// Whether somebody heard a theme in this book.
    pub fn is_kept(&self, theme: &Theme, characters: &[Character]) -> bool {
        let place = first_place(characters, theme.character);
        let mut kept = self.kept.iter();
        kept.any(|(kept, tracks)| Some(*kept) == place && *tracks == theme.tracks)
    }
}

/// Where the book names a character for the first time.
fn first_place(characters: &[Character], character: usize) -> Option<Place> {
    let first = characters.get(character)?.mentions.first()?;
    Some(first.place())
}

impl Director {
    /// The characters of the book, the most important first.
    pub fn characters(&self) -> &[Character] {
        &self.cues.characters
    }

    /// The themes that the characters of the book have now.
    pub fn themes(&self) -> &[Theme] {
        &self.cast.themes.list
    }

    /// The theme that a track belongs to.
    pub fn theme_of(&self, track: &TrackId) -> Option<&Theme> {
        self.cast.themes.of(self.cast.themes.owner(track)?)
    }

    /// The suggested themes that somebody heard since the book opened, so that the caller can give
    /// them back the next time.
    pub fn kept_themes(&self) -> &[(Place, Vec<TrackId>)] {
        &self.cast.kept
    }

    /// Takes the characters of the open book.
    pub(super) fn meet_characters(&mut self, characters: Vec<Character>, now: Duration) {
        let owner = self.owner_now();
        let visit = self.cast.visit.take();
        let place = visit.and_then(|visit| first_place(self.characters(), visit.character));
        Arc::make_mut(&mut self.cues).meet(characters);
        // Now the numbers can mean other characters.
        self.cast.visit = visit.and_then(|visit| {
            let character = character_at(self.characters(), place?)?;
            Some(Visit { character, ..visit })
        });
        self.find_themes(owner, now);
    }

    /// Forgets everything about the characters of the book.
    pub(super) fn forget_cast(&mut self) {
        self.cast.themes = Arc::default();
        self.cast.kept.clear();
        self.cast.visit = None;
    }

    /// Finds the themes again, because something that they depend on changed.
    pub(super) fn suggest(&mut self, now: Duration) {
        self.find_themes(self.owner_now(), now);
    }

    /// The first place of the character whose theme plays now.
    pub(super) fn owner_now(&self) -> Option<Place> {
        let (State::Playing(play) | State::Planned(play) | State::Paused(play)) = &self.state
        else {
            return None;
        };
        first_place(self.characters(), self.cast.themes.owner(&play.track)?)
    }

    /// Finds the themes, and says why the track goes on if it was the theme of somebody else.
    pub(super) fn find_themes(&mut self, owner: Option<Place>, now: Duration) {
        if self.cues.characters.is_empty() {
            return;
        }
        let situation = self.situation(Duration::ZERO, None, None);
        let has_player = |track: &Track| {
            let mut sources = track.sources.iter();
            sources.any(|source| self.players.contains(&source.kind()))
        };
        let tracks: Vec<&Track> = self
            .tracks
            .values()
            .filter(|track| situation.is_allowed(track) && has_player(track))
            .collect();
        // A theme that the person blocked gives its place to a new one.
        let is_alive = |theme: &&(Place, Vec<TrackId>)| {
            let mut known = theme.1.iter().filter_map(|id| self.tracks.get(id));
            known.any(|track| !self.choices.blocked.contains(&track.id))
        };
        let heard = self.choices.kept_themes.iter().chain(&self.cast.kept);
        let heard = heard.filter(is_alive);
        self.cast.themes = Arc::new(Themes::new(
            &self.cues,
            &tracks,
            &self.tracks,
            &self.choices.themes,
            heard,
            &self.config,
        ));
        let owner = owner.and_then(|place| character_at(self.characters(), place));
        if let State::Playing(play) | State::Planned(play) | State::Paused(play) = &self.state
            && matches!(play.reasons.first(), Some(Reason::Theme(_)))
            && self.cast.themes.owner(&play.track) != owner
        {
            let reasons = self.reasons_here(&play.track, now);
            if let State::Playing(play) | State::Planned(play) | State::Paused(play) =
                &mut self.state
            {
                play.reasons = reasons;
            }
        }
        // The track that sounds can be a part of a theme only since now.
        if let State::Playing(play) | State::Planned(play) = &self.state
            && play.sound == Sound::Sounding
        {
            self.cast.keep(play, &self.cues.characters);
        }
    }

    /// Follows the reader from one character to another.
    pub(super) fn visit(&mut self, now: Duration) {
        let Some(scene) = self.scene(now) else {
            return;
        };
        let cue = &self.cues.list[scene];
        let old = self.cast.visit;
        self.cast.visit = match cue.leader {
            Some(leader) => old
                .filter(|visit| visit.character == leader)
                .or(Some(Visit {
                    character: leader,
                    since: now,
                })),
            None => old.filter(|visit| cue.present.contains(&visit.character)),
        };
    }

    /// The leader of a scene, if they have a theme and the reader knows them.
    pub(super) fn known_leader(&self, leader: Option<usize>, now: Duration) -> Option<usize> {
        leader.filter(|leader| self.cast.themes.of(*leader).is_some() && self.is_met(*leader, now))
    }

    /// The leader of a scene, if their theme can start there: the reader knows them, they come back
    /// after an absence, and the theme has rested.
    pub(super) fn theme_to_start(&self, leader: Option<usize>, now: Duration) -> Option<usize> {
        let leader = self.known_leader(leader, now)?;
        let theme = self.cast.themes.of(leader)?;
        let tracks = theme.tracks.iter().chain(&theme.stand_ins);
        let heard = tracks.filter_map(|id| self.heard.get(id));
        let Some(last) = heard.max() else {
            return Some(leader);
        };
        let was_heard = self
            .cast
            .visit
            .is_some_and(|visit| visit.character == leader && visit.since <= *last);
        let has_rested = now.saturating_sub(*last) >= self.config.theme_rest;
        (has_rested && !was_heard).then_some(leader)
    }

    /// The side of the theme that a track is in the scene of this moment.
    pub(super) fn theme_here(&self, track: &TrackId, now: Duration) -> Option<Version> {
        let owner = self.cast.themes.owner(track)?;
        let cue = &self.cues.list[self.scene(now)?];
        self.known_leader(cue.leader, now)
            .filter(|leader| *leader == owner)?;
        Some(Version::of(&self.tracks.get(track)?.tags))
    }

    /// Whether the person has already read the name of a character.
    pub(super) fn is_met(&self, character: usize, now: Duration) -> bool {
        first_place(&self.cues.characters, character)
            .zip(self.reading.point(now))
            .is_some_and(|(first, point)| self.cues.extent.of(first) <= point)
    }

    /// The longest track of a theme that can start now, so that themes stay a small part of the
    /// music.
    pub(super) fn theme_time(&self, now: Duration) -> Duration {
        let (mut music, mut themed) = (self.cast.music, self.cast.themed);
        if let State::Playing(play) | State::Planned(play) | State::Paused(play) = &self.state {
            let time = play.sounded(now);
            music += time;
            if self.cast.themes.owner(&play.track).is_some() {
                themed += time;
            }
        }
        let share = self.config.theme_share.clamp(0.0, 1.0);
        let left = music.as_secs_f32() * share - themed.as_secs_f32();
        // The track itself is music too.
        Duration::try_from_secs_f32(left / (1.0 - share)).unwrap_or_default()
    }
}
