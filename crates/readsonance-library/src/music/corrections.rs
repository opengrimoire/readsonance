//! What a person says about a track. It travels between their devices, and it always wins.

use std::collections::{BTreeMap, BTreeSet};

use readsonance_music::catalog::{Claims, TrackId};
use readsonance_music::vocabulary::{Amount, Color, Function, Mood, Setting, Style, Vocals};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sqlx::Row;

use crate::changes::{Kind, Writer};
use crate::error::LibraryError;
use crate::store::Library;

/// One thing that a person says about a track. An empty value gives the choice back to the app.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "field", content = "value", rename_all = "kebab-case")]
pub enum Correction {
    /// From dark to bright.
    Mood(Option<Mood>),
    /// From still to full of action.
    Energy(Option<Amount>),
    /// From safe to threatening.
    Tension(Option<Amount>),
    /// All the scenes that the track fits.
    Functions(Option<BTreeSet<Function>>),
    /// All the places that it fits.
    Settings(Option<BTreeSet<Setting>>),
    /// All its periods and cultures.
    Colors(Option<BTreeSet<Color>>),
    /// How it uses voices.
    Vocals(Option<Vocals>),
    /// Where it comes from.
    Style(Option<Style>),
    /// Whether it never plays.
    Blocked(bool),
}

/// The tags that a track can have several of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TagGroup {
    /// The scenes that it fits.
    Functions,
    /// The places that it fits.
    Settings,
    /// Its periods and cultures.
    Colors,
}

/// Everything that a person said about a track.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrackChoices {
    /// The tags and the voice.
    pub claims: Claims,
    /// Where it comes from.
    pub style: Option<Style>,
    /// The groups of tags that the person emptied on purpose, because none of them fits.
    pub empty: BTreeSet<TagGroup>,
    /// Whether it never plays.
    pub blocked: bool,
}

impl TrackChoices {
    /// Whether the person said something about a group, also that none of its tags fits.
    pub fn says(&self, group: TagGroup) -> bool {
        let tags = &self.claims.tags;
        self.empty.contains(&group)
            || match group {
                TagGroup::Functions => !tags.functions.is_empty(),
                TagGroup::Settings => !tags.settings.is_empty(),
                TagGroup::Colors => !tags.colors.is_empty(),
            }
    }

    /// Takes what this one does not say from what the person said about the same track under
    /// another ID.
    pub fn fill_from(&mut self, other: &Self) {
        for group in &other.empty {
            if !self.says(*group) {
                self.empty.insert(*group);
            }
        }
        let mut claims = other.claims.clone();
        for group in &self.empty {
            clear(&mut claims, *group);
        }
        self.claims.fill_from(&claims);
        self.style = self.style.or(other.style);
        self.blocked |= other.blocked;
    }

    /// Takes away the tags of the groups that the person emptied.
    pub fn clear_empty(&self, claims: &mut Claims) {
        for group in &self.empty {
            clear(claims, *group);
        }
    }
}

fn clear(claims: &mut Claims, group: TagGroup) {
    match group {
        TagGroup::Functions => claims.tags.functions.clear(),
        TagGroup::Settings => claims.tags.settings.clear(),
        TagGroup::Colors => claims.tags.colors.clear(),
    }
}

const MOOD: &str = "mood";
const ENERGY: &str = "energy";
const TENSION: &str = "tension";
const FUNCTIONS: &str = "functions";
const SETTINGS: &str = "settings";
const COLORS: &str = "colors";
const VOCALS: &str = "vocals";
const STYLE: &str = "style";
const BLOCKED: &str = "blocked";

impl Library {
    /// Changes what a person says about some tracks, such as those of an album.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn correct_tracks(
        &self,
        tracks: &[TrackId],
        corrections: &[Correction],
    ) -> Result<(), LibraryError> {
        let mut writer = self.writer().await?;
        for track in tracks {
            let record = track.as_str();
            for correction in corrections {
                let kind = Kind::Track;
                match correction {
                    Correction::Mood(value) => writer.set(kind, record, MOOD, value).await?,
                    Correction::Energy(value) => writer.set(kind, record, ENERGY, value).await?,
                    Correction::Tension(value) => writer.set(kind, record, TENSION, value).await?,
                    Correction::Functions(value) => {
                        writer.set(kind, record, FUNCTIONS, value).await?;
                    }
                    Correction::Settings(value) => {
                        writer.set(kind, record, SETTINGS, value).await?;
                    }
                    Correction::Colors(value) => writer.set(kind, record, COLORS, value).await?,
                    Correction::Vocals(value) => writer.set(kind, record, VOCALS, value).await?,
                    Correction::Style(value) => writer.set(kind, record, STYLE, value).await?,
                    Correction::Blocked(value) => writer.set(kind, record, BLOCKED, value).await?,
                }
            }
            describe(&mut writer, track).await?;
        }
        writer.commit().await
    }

    /// What the person said about each track. Tracks without a choice are not here.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn track_choices(&self) -> Result<BTreeMap<TrackId, TrackChoices>, LibraryError> {
        let rows = sqlx::query("SELECT record, field, value FROM fields WHERE kind = ?")
            .bind(Kind::Track.as_str())
            .fetch_all(&self.pool)
            .await?;
        let mut all = BTreeMap::<TrackId, TrackChoices>::new();
        for row in &rows {
            let record: String = row.try_get("record")?;
            let id = TrackId::try_from(record).map_err(|_| LibraryError::Value("track"))?;
            let choices = all.entry(id).or_default();
            let tags = &mut choices.claims.tags;
            let value: &str = row.try_get("value")?;
            match row.try_get::<&str, _>("field")? {
                MOOD => tags.mood = read(value),
                ENERGY => tags.energy = read(value),
                TENSION => tags.tension = read(value),
                FUNCTIONS => {
                    tags.functions = read_set(value, TagGroup::Functions, &mut choices.empty);
                }
                SETTINGS => {
                    tags.settings = read_set(value, TagGroup::Settings, &mut choices.empty);
                }
                COLORS => tags.colors = read_set(value, TagGroup::Colors, &mut choices.empty),
                VOCALS => choices.claims.vocals = read(value),
                STYLE => choices.style = read(value),
                BLOCKED => choices.blocked = read(value).unwrap_or(false),
                _ => {}
            }
        }
        all.retain(|_, choices| *choices != TrackChoices::default());
        Ok(all)
    }
}

/// A value that another version of the app wrote in another form counts as no choice.
fn read<T: DeserializeOwned>(value: &str) -> Option<T> {
    serde_json::from_str::<Option<T>>(value).ok().flatten()
}

fn read_set<T: DeserializeOwned + Ord>(
    value: &str,
    group: TagGroup,
    empty: &mut BTreeSet<TagGroup>,
) -> BTreeMap<T, Amount> {
    let Some(tags) = read::<BTreeSet<T>>(value) else {
        return BTreeMap::new();
    };
    if tags.is_empty() {
        empty.insert(group);
    }
    tags.into_iter()
        .map(|tag| (tag, Amount::clamped(1.0)))
        .collect()
}

/// Stores the texts that find the same track on another device, where it has another ID.
pub(super) async fn describe(writer: &mut Writer, track: &TrackId) -> Result<(), LibraryError> {
    let row =
        sqlx::query("SELECT title, artist, album, identity, seconds FROM tracks WHERE id = ?")
            .bind(track.as_str())
            .fetch_optional(writer.connection())
            .await?;
    // A track of the catalog has the same ID everywhere.
    let Some(row) = row else { return Ok(()) };
    for field in ["title", "artist", "album", "identity"] {
        let value: Option<String> = row.try_get(field)?;
        writer
            .set(Kind::Track, track.as_str(), field, &value)
            .await?;
    }
    let seconds: Option<f64> = row.try_get("seconds")?;
    writer
        .set(Kind::Track, track.as_str(), "seconds", &seconds)
        .await
}
