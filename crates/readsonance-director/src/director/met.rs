//! Shows the characters that the person has met, and nobody else.

use std::cmp::Reverse;
use std::time::Duration;

use readsonance_book::Locator;
use readsonance_music::catalog::TrackId;
use readsonance_scenes::{Character, Place, character_at};

use super::{Director, Plan};
use crate::choice::{Moment, Situation, rank};
use crate::cues::Cue;
use crate::themes::{Origin, Theme, Version};
use crate::track::{ThemeChoice, Track};

/// After this many scenes that somebody leads, the reader knows that they matter.
const LEAST_LED: usize = 2;

/// A character whom the person has met.
#[derive(Clone, Debug, PartialEq)]
pub struct Met<'a> {
    /// The character. It has more than the person knows, so do not show it.
    pub character: &'a Character,
    /// The names that the person can know them by, the most usual first. There is always one.
    pub names: Vec<&'a str>,
    /// Whether the person wants no theme for them.
    pub is_off: bool,
    /// Where their theme comes from, if they have one that the person can know.
    pub origin: Option<Origin>,
    /// The tracks of their theme, if the person can know it.
    pub tracks: Vec<ThemeTrack<'a>>,
}

/// A track that is a part of a theme, or that can be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThemeTrack<'a> {
    /// The track.
    pub track: &'a TrackId,
    /// The side of a character that it shows, if this device knows the track.
    pub version: Option<Version>,
    /// Whether it can play now.
    pub can_play: bool,
}

impl Director {
    /// The name of the character whose theme has a track, if the person has read a name of them.
    pub fn theme_name(&self, track: &TrackId, now: Duration) -> Option<&str> {
        let character = self.theme_of(track)?.character;
        self.characters()
            .get(character)?
            .name_before(self.read_until(now)?)
    }

    /// The first place that names the character whose theme has a track.
    pub fn theme_place(&self, track: &TrackId) -> Option<Locator> {
        let character = self.theme_of(track)?.character;
        Some(self.characters().get(character)?.place)
    }

    /// The name of the character that a place names, if the person has read a name of them.
    pub fn name_at(&self, place: Place, now: Duration) -> Option<&str> {
        let characters = self.characters();
        characters[character_at(characters, place)?].name_before(self.read_until(now)?)
    }

    /// The place that the person has reached.
    fn read_until(&self, now: Duration) -> Option<Place> {
        Some(self.cues.extent.place(self.reading.point(now)?))
    }
}

impl Plan {
    /// The name of the character whose theme has a track, if the person has read a name of them.
    pub fn theme_name(&self, track: &TrackId) -> Option<&str> {
        self.director.theme_name(track, self.now)
    }

    /// The characters whom the person has met. The first one is who was named most until now,
    /// because the order of the whole book would tell who matters later.
    pub fn met(&self) -> Vec<Met<'_>> {
        let director = &self.director;
        let Some(point) = director.read_until(self.now) else {
            return Vec::new();
        };
        let characters = director.characters().iter().enumerate();
        let mut met: Vec<_> = characters
            .filter_map(|(number, character)| {
                let names = character.names_before(point);
                let mentions = character.mentions_between((0, 0), point).len();
                (!names.is_empty()).then(|| (mentions, self.meet(number, names, point)))
            })
            .collect();
        met.sort_by(|(mentions, one), (more, other)| {
            let count = Reverse(mentions).cmp(&Reverse(more));
            count.then_with(|| one.names.cmp(&other.names))
        });
        met.into_iter().map(|(_, met)| met).collect()
    }

    /// The theme of a character, if the person can know that they have one. The suggested one comes
    /// from the whole book, so it would tell who matters later.
    fn known_theme(&self, number: usize, point: Place) -> Option<&Theme> {
        let director = &self.director;
        let theme = director.cast.themes.of(number)?;
        let is_known = theme.origin != Origin::Suggested
            || director.cast.is_kept(theme, director.characters())
            || self.led_until(number, point).count() >= LEAST_LED;
        is_known.then_some(theme)
    }

    /// The scenes that a character leads until a place.
    fn led_until(&self, number: usize, point: Place) -> impl Iterator<Item = &Cue> {
        let cues = &self.director.cues;
        let end = cues.extent.of(point);
        let led = cues.list.iter();
        led.filter(move |cue| cue.leader == Some(number) && cue.start <= end)
    }

    fn meet<'a>(&'a self, number: usize, names: Vec<&'a str>, point: Place) -> Met<'a> {
        let director = &self.director;
        let situation = self.situation(None);
        let theme = self.known_theme(number, point);
        let mut choices = director.choices.themes.iter();
        // The newest one is the first.
        let choice = choices
            .find(|(place, _)| character_at(director.characters(), *place) == Some(number))
            .map(|(_, choice)| choice);
        Met {
            character: &director.characters()[number],
            names,
            is_off: choice == Some(&ThemeChoice::Off),
            origin: theme.map(|theme| theme.origin),
            tracks: theme
                .into_iter()
                .flat_map(|theme| &theme.tracks)
                .map(|track| self.theme_track(&situation, track))
                .collect(),
        }
    }

    fn theme_track<'a>(&'a self, situation: &Situation<'_>, id: &'a TrackId) -> ThemeTrack<'a> {
        let director = &self.director;
        let track = director.tracks.get(id);
        ThemeTrack {
            track: id,
            version: track.map(|track| Version::of(&track.tags)),
            can_play: track.is_some_and(|track| self.can_play(situation, track)),
        }
    }

    fn can_play(&self, situation: &Situation<'_>, track: &Track) -> bool {
        !self.director.choices.blocked.contains(&track.id) && situation.source(track).is_some()
    }

    /// The tracks that can be in the theme of the character that a place names: first the ones that
    /// are in it, then the rest of their soundtracks, and then what fits the scenes that the person
    /// has read about them. Nothing, when the person has not met them.
    pub fn theme_tracks(&self, place: Place) -> Option<Vec<ThemeTrack<'_>>> {
        let director = &self.director;
        let point = director.read_until(self.now)?;
        let number = character_at(director.characters(), place)?;
        if director.characters()[number].names_before(point).is_empty() {
            return None;
        }

        let led = self.led_until(number, point);
        let led: Vec<_> = led.map(|cue| &cue.scene.tags).collect();
        let situation = self.situation(None);
        let theme = self.known_theme(number, point);
        let inside = theme.map_or(&[][..], |theme| &theme.tracks);
        let soundtracks: Vec<_> = inside
            .iter()
            .filter_map(|id| director.tracks.get(id)?.soundtrack.as_ref())
            .collect();
        let mut tracks: Vec<_> = director
            .tracks
            .values()
            .filter(|track| inside.contains(&track.id) || self.can_play(&situation, track))
            .map(|track| {
                let nearness = if inside.contains(&track.id) {
                    0
                } else if track
                    .soundtrack
                    .as_ref()
                    .is_some_and(|name| soundtracks.contains(&name))
                {
                    1
                } else {
                    2
                };
                let ranks = led
                    .iter()
                    .map(|scene| rank(&Moment::only(scene), &track.tags, &director.config).0);
                (nearness, ranks.fold(f32::MIN, f32::max), track)
            })
            .collect();
        tracks.sort_by(|(near, rank, track), (other_near, other_rank, other)| {
            near.cmp(other_near)
                .then(other_rank.total_cmp(rank))
                .then_with(|| track.id.cmp(&other.id))
        });
        // A theme can have tracks that this device does not know. The person can remove them too.
        let unknown = inside.iter().filter(|id| !director.tracks.contains_key(id));
        let ids = unknown.chain(tracks.iter().map(|(_, _, track)| &track.id));
        Some(ids.map(|id| self.theme_track(&situation, id)).collect())
    }
}
