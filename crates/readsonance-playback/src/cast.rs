//! What the person sees of the characters whom they have met, and of their themes.

use readsonance_book::Locator;
use readsonance_director::{Met, Origin, ThemeTrack, Version};
use readsonance_music::catalog::TrackId;
use serde::Serialize;

use crate::conductor::TrackNames;
use crate::scenes::{BookScenes, MOST_TRACKS, Search};

/// A character whom the person has met.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BookCharacter {
    /// The first place that names them. The choices about them belong there.
    pub place: Locator,
    /// The name that the book uses most, of the ones that the person has read.
    pub name: String,
    /// The other names that the person has read.
    pub more_names: Vec<String>,
    /// Whether the person joined names into this character.
    pub is_joined: bool,
    /// Who decides their theme.
    pub theme: ThemeState,
    /// The tracks of their theme.
    pub tracks: Vec<CharacterTrack>,
}

/// Who decides the theme of a character.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeState {
    /// The app does. Most characters have no theme.
    Automatic,
    /// The person chose its tracks.
    Chosen,
    /// The person wants none.
    Off,
}

/// A track that is a part of a theme, or that can be.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CharacterTrack {
    /// The track.
    pub id: TrackId,
    /// Its names. A theme from another device can have a track that this one does not know.
    pub names: Option<TrackNames>,
    /// The side of a character that it shows.
    pub version: Option<Version>,
    /// Whether it can play now.
    pub can_play: bool,
}

impl BookScenes {
    /// The characters whom the person has met, the most named first.
    pub fn characters(&self) -> Vec<BookCharacter> {
        self.plan
            .met()
            .into_iter()
            .filter_map(|met| self.character(met))
            .collect()
    }

    /// The tracks that can be in the theme of a character and that have all words of a search in
    /// their names, the best first. Nothing, when the person has not met the character.
    pub fn theme_tracks(&self, place: Locator, query: &str) -> Option<Vec<CharacterTrack>> {
        let search = Search::new(query);
        let tracks = self.plan.theme_tracks((place.section, place.offset))?;
        let found = tracks
            .into_iter()
            .map(|track| self.character_track(track))
            .filter(|track| {
                track
                    .names
                    .as_ref()
                    .is_some_and(|names| search.finds(names))
            });
        Some(found.take(MOST_TRACKS).collect())
    }

    fn character(&self, met: Met<'_>) -> Option<BookCharacter> {
        let place = met.character.place;
        let mut names = met.names.into_iter().map(str::to_owned);
        Some(BookCharacter {
            place,
            name: names.next()?,
            more_names: names.collect(),
            is_joined: self
                .joins
                .iter()
                .any(|(one, other)| *one == place || *other == place),
            theme: match met.origin {
                _ if met.is_off => ThemeState::Off,
                Some(Origin::Chosen) => ThemeState::Chosen,
                Some(Origin::Heard | Origin::Suggested) | None => ThemeState::Automatic,
            },
            tracks: met
                .tracks
                .into_iter()
                .map(|track| self.character_track(track))
                .collect(),
        })
    }

    fn character_track(&self, track: ThemeTrack<'_>) -> CharacterTrack {
        CharacterTrack {
            id: track.track.clone(),
            names: self.pool.track(track.track).map(TrackNames::from),
            version: track.version,
            can_play: track.can_play,
        }
    }
}
