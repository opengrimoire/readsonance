//! What a person says about a track. It travels between their devices, and it always wins.

use std::collections::{BTreeMap, BTreeSet};

use readsonance_music::catalog::{Claims, TrackId, VideoId};
use readsonance_music::sound::SoundId;
use readsonance_music::vocabulary::{Amount, Color, Function, Mood, Setting, Style, Vocals};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::Row;

use crate::changes::{Kind, Writer, read_choice};
use crate::error::LibraryError;
use crate::merge::rewritten;
use crate::store::Library;

use super::videos::{TWIN, VIDEO};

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

// What finds the same recording on another device.
pub(super) const TITLE: &str = "title";
pub(super) const ARTIST: &str = "artist";
pub(super) const ALBUM: &str = "album";
pub(super) const IDENTITY: &str = "identity";
pub(super) const SECONDS: &str = "seconds";
pub(super) const SOUNDS: &str = "sounds";
/// The most files whose sound describes a track.
const MOST_SOUNDS: usize = 4;

/// The text of a value that another device sent about a track.
pub(crate) fn checked(record: &str, field: &str, value: &Value) -> Option<String> {
    let id = TrackId::try_from(record.to_owned()).ok()?;
    match field {
        MOOD => rewritten::<Option<Mood>>(value, |_| true),
        ENERGY | TENSION => rewritten::<Option<Amount>>(value, |_| true),
        FUNCTIONS => rewritten::<Option<BTreeSet<Function>>>(value, |_| true),
        SETTINGS => rewritten::<Option<BTreeSet<Setting>>>(value, |_| true),
        COLORS => rewritten::<Option<BTreeSet<Color>>>(value, |_| true),
        VOCALS => rewritten::<Option<Vocals>>(value, |_| true),
        STYLE => rewritten::<Option<Style>>(value, |_| true),
        BLOCKED => rewritten::<bool>(value, |_| true),
        TITLE | ARTIST | ALBUM | IDENTITY => rewritten::<Option<String>>(value, |_| true),
        SECONDS => {
            let seconds = Option::<f64>::deserialize(value).ok()?;
            let is_length = seconds.is_none_or(|seconds| seconds.is_finite() && seconds >= 0.0);
            is_length.then(|| serde_json::to_string(&seconds.map(short)).ok())?
        }
        SOUNDS => rewritten::<Vec<SoundId>>(value, |sounds| sounds.len() <= MOST_SOUNDS),
        VIDEO => rewritten::<Option<VideoId>>(value, |video| {
            video
                .as_ref()
                .is_none_or(|video| TrackId::of_video(video) == id)
        }),
        TWIN => rewritten::<Option<TrackId>>(value, |_| true),
        _ => None,
    }
}

/// A length with three decimals. More of them can change on the way through JSON.
fn short(seconds: f64) -> f64 {
    (seconds * 1000.0).round() / 1000.0
}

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
            // Another device can have a newer choice for the same recording under another ID, so an
            // equal value counts as new too.
            for correction in corrections {
                let kind = Kind::Track;
                match correction {
                    Correction::Mood(value) => writer.renew(kind, record, MOOD, value).await?,
                    Correction::Energy(value) => writer.renew(kind, record, ENERGY, value).await?,
                    Correction::Tension(value) => {
                        writer.renew(kind, record, TENSION, value).await?
                    }
                    Correction::Functions(value) => {
                        writer.renew(kind, record, FUNCTIONS, value).await?;
                    }
                    Correction::Settings(value) => {
                        writer.renew(kind, record, SETTINGS, value).await?;
                    }
                    Correction::Colors(value) => writer.renew(kind, record, COLORS, value).await?,
                    Correction::Vocals(value) => writer.renew(kind, record, VOCALS, value).await?,
                    Correction::Style(value) => writer.renew(kind, record, STYLE, value).await?,
                    Correction::Blocked(value) => {
                        writer.renew(kind, record, BLOCKED, value).await?
                    }
                }
            }
            describe(&mut writer, track).await?;
        }
        writer.commit().await
    }

    /// What the person said about each track, under its ID on this device. Tracks without a choice
    /// are not here.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn track_choices(&self) -> Result<BTreeMap<TrackId, TrackChoices>, LibraryError> {
        let others = self.other_ids().await?;
        // One recording can have several IDs. The newest choice comes last, so it wins.
        let rows = sqlx::query(
            "SELECT record, field, value FROM fields WHERE kind = ? ORDER BY clock, device, record",
        )
        .bind(Kind::Track.as_str())
        .fetch_all(&self.pool)
        .await?;
        let mut all = BTreeMap::<TrackId, TrackChoices>::new();
        for row in &rows {
            let Ok(id) = TrackId::try_from(row.try_get::<String, _>("record")?) else {
                continue;
            };
            let choices = all.entry(others.here(id)).or_default();
            let tags = &mut choices.claims.tags;
            let value: &str = row.try_get("value")?;
            match row.try_get::<&str, _>("field")? {
                MOOD => tags.mood = read_choice(value),
                ENERGY => tags.energy = read_choice(value),
                TENSION => tags.tension = read_choice(value),
                FUNCTIONS => {
                    tags.functions = read_set(value, TagGroup::Functions, &mut choices.empty);
                }
                SETTINGS => {
                    tags.settings = read_set(value, TagGroup::Settings, &mut choices.empty);
                }
                COLORS => tags.colors = read_set(value, TagGroup::Colors, &mut choices.empty),
                VOCALS => choices.claims.vocals = read_choice(value),
                STYLE => choices.style = read_choice(value),
                BLOCKED => choices.blocked = read_choice(value).unwrap_or(false),
                _ => {}
            }
        }
        all.retain(|_, choices| *choices != TrackChoices::default());
        Ok(all)
    }
}

fn read_set<T: DeserializeOwned + Ord>(
    value: &str,
    group: TagGroup,
    empty: &mut BTreeSet<TagGroup>,
) -> BTreeMap<T, Amount> {
    empty.remove(&group);
    let Some(tags) = read_choice::<BTreeSet<T>>(value) else {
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
pub(crate) async fn describe(writer: &mut Writer, track: &TrackId) -> Result<(), LibraryError> {
    let row =
        sqlx::query("SELECT title, artist, album, identity, seconds FROM tracks WHERE id = ?")
            .bind(track.as_str())
            .fetch_optional(writer.connection())
            .await?;
    // A track of the catalog has the same ID everywhere.
    let Some(row) = row else { return Ok(()) };
    for field in [TITLE, ARTIST, ALBUM, IDENTITY] {
        let value: Option<String> = row.try_get(field)?;
        writer
            .set(Kind::Track, track.as_str(), field, &value)
            .await?;
    }
    let seconds: Option<f64> = row.try_get(SECONDS)?;
    writer
        .set(Kind::Track, track.as_str(), SECONDS, &seconds.map(short))
        .await?;
    let sounds: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT sound FROM music_files
         WHERE track = ? AND sound IS NOT NULL ORDER BY sound LIMIT ?",
    )
    .bind(track.as_str())
    .bind(i64::try_from(MOST_SOUNDS).unwrap_or(i64::MAX))
    .fetch_all(writer.connection())
    .await?;
    // Another device can know a sound that this one did not hear yet.
    if sounds.is_empty() {
        return Ok(());
    }
    writer
        .set(Kind::Track, track.as_str(), SOUNDS, &sounds)
        .await
}
