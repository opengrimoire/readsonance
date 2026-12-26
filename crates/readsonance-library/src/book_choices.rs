//! What a person chooses about the music of a book. It travels between their devices.

use std::collections::BTreeSet;
use std::ops::Range;

use readsonance_book::Locator;
use readsonance_music::TagCorrection;
use readsonance_music::catalog::TrackId;
use readsonance_music::vocabulary::Style;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::Row;
use sqlx::sqlite::SqliteRow;

use crate::changes::{Kind, Writer, read_choice};
use crate::error::LibraryError;
use crate::id::BookId;
use crate::merge::rewritten;
use crate::music::describe;
use crate::store::Library;

const STYLE: &str = "style";
const LYRICS: &str = "lyrics";
const LOCK: &str = "lock";
/// The start of the name of each field with the track of a scene. The place follows.
const SCENE_LOCK: &str = "scene-lock/";
/// The start of the name of each field with a tag of a scene. The part and the place follow.
const SCENE_TAGS: &str = "scene-tags/";
/// The start of the name of each field with the theme of a character. The place follows.
const THEME: &str = "theme/";
/// The start of the name of each field with a theme that the app suggested and the person heard. It
/// is another field, so that the app never writes over what the person says.
const KEPT_THEME: &str = "kept-theme/";
/// The start of the name of each field that joins two characters. Their two places follow.
const JOIN: &str = "join/";

/// The most tracks in the theme of a character.
pub const MOST_THEME_TRACKS: usize = 50;

/// The theme of a character.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BookTheme {
    /// The one that the app suggests. It is a choice too, because an older one can come from another
    /// place of the same character.
    Automatic,
    /// No theme.
    Off,
    /// These tracks.
    Tracks(Vec<TrackId>),
}

/// One choice about the music of a book.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "field", content = "value", rename_all = "kebab-case")]
pub enum BookChoice {
    /// Plays only this style, or all of them.
    Style(Option<Style>),
    /// Whether songs with words can play.
    Lyrics(bool),
    /// The only track of the book, or none.
    Lock(Option<TrackId>),
    /// The track of one scene, or none.
    SceneLock {
        /// Where the scene starts.
        start: Locator,
        /// Where it ends.
        end: Locator,
        /// The first text that the person sees. The choice stays there when the scenes move.
        place: Locator,
        /// The track.
        track: Option<TrackId>,
    },
    /// One part of the tags of a scene.
    SceneTags {
        /// Where the scene starts.
        start: Locator,
        /// Where it ends.
        end: Locator,
        /// A place inside the scene. The choice stays there when the scenes move.
        place: Locator,
        /// What the person says about the scene.
        correction: TagCorrection,
    },
    /// The theme of a character.
    Theme {
        /// The place that names the character first.
        place: Locator,
        /// The theme.
        theme: BookTheme,
    },
    /// Two names are of the same character.
    Join {
        /// The place that has one of the names first.
        one: Locator,
        /// The place that has the other name first.
        other: Locator,
    },
    /// The names that the person joined into the character of this place are of different characters.
    Separate {
        /// The place that names the character first.
        place: Locator,
    },
}

/// Everything that a person chose about the music of a book.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BookChoices {
    /// The only style that plays.
    pub style: Option<Style>,
    /// Whether songs with words can play.
    pub lyrics: bool,
    /// The only track of the book.
    pub lock: Option<TrackId>,
    /// The tracks of scenes, by a place inside each scene. The newest comes first, and it wins when
    /// two of them are in one scene.
    pub scene_locks: Vec<(Locator, TrackId)>,
    /// The tags of scenes, by a place inside each scene. The newest comes first, and it wins when
    /// two of them are about the same part of one scene.
    pub scene_tags: Vec<(Locator, TagCorrection)>,
    /// The themes of characters, by a place that names each one. The newest comes first, and it wins
    /// when two of them are about one character.
    pub themes: Vec<(Locator, BookTheme)>,
    /// The suggested themes that the person heard, in the same form.
    pub kept_themes: Vec<(Locator, Vec<TrackId>)>,
    /// The places of two names of the same character.
    pub joins: Vec<(Locator, Locator)>,
}

/// A stored choice about the scene that contains a place.
trait InScene: Serialize + DeserializeOwned {
    fn place(&self) -> Locator;

    /// Whether it says something.
    fn has_value(&self) -> bool;

    /// The same choice, which says nothing any more. It stays, so that other devices learn it.
    fn emptied(self) -> Self;
}

#[derive(Debug, Serialize, Deserialize)]
struct SceneLock {
    place: Locator,
    track: Option<TrackId>,
}

impl InScene for SceneLock {
    fn place(&self) -> Locator {
        self.place
    }

    fn has_value(&self) -> bool {
        self.track.is_some()
    }

    fn emptied(self) -> Self {
        Self {
            track: None,
            ..self
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct SceneTag {
    place: Locator,
    correction: TagCorrection,
}

impl InScene for SceneTag {
    fn place(&self) -> Locator {
        self.place
    }

    fn has_value(&self) -> bool {
        self.correction.has_value()
    }

    fn emptied(self) -> Self {
        Self {
            correction: self.correction.without_value(),
            ..self
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Theme {
    place: Locator,
    theme: BookTheme,
}

#[derive(Debug, Serialize, Deserialize)]
struct KeptTheme {
    place: Locator,
    tracks: Vec<TrackId>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Join {
    one: Locator,
    other: Locator,
    /// A pair that is not joined any more stays, so that other devices learn it.
    is_joined: bool,
}

impl Join {
    fn field(&self) -> String {
        let (one, other) = (field_of(&self.one), field_of(&self.other));
        format!("{JOIN}{one}/{other}")
    }
}

/// The text of a value that another device sent for a field of this file. The place in the name of
/// the field is the one in the value.
pub(crate) fn checked(field: &str, value: &Value) -> Option<String> {
    let is_at = |start: &str, place: &Locator| field == format!("{start}{}", field_of(place));
    match field {
        STYLE => rewritten::<Option<Style>>(value, |_| true),
        LYRICS => rewritten::<bool>(value, |_| true),
        LOCK => rewritten::<Option<TrackId>>(value, |_| true),
        _ if field.starts_with(SCENE_LOCK) => {
            rewritten::<SceneLock>(value, |lock| is_at(SCENE_LOCK, &lock.place))
        }
        _ if field.starts_with(SCENE_TAGS) => rewritten::<SceneTag>(value, |tag| {
            let start = format!("{SCENE_TAGS}{}/", tag.correction.part().name());
            is_at(&start, &tag.place)
        }),
        _ if field.starts_with(THEME) => rewritten::<Theme>(value, |theme| {
            let is_short = match &theme.theme {
                BookTheme::Tracks(tracks) => tracks.len() <= MOST_THEME_TRACKS,
                BookTheme::Automatic | BookTheme::Off => true,
            };
            is_short && is_at(THEME, &theme.place)
        }),
        _ if field.starts_with(KEPT_THEME) => rewritten::<KeptTheme>(value, |theme| {
            theme.tracks.len() <= MOST_THEME_TRACKS && is_at(KEPT_THEME, &theme.place)
        }),
        _ if field.starts_with(JOIN) => {
            rewritten::<Join>(value, |join| join.one < join.other && field == join.field())
        }
        _ => None,
    }
}

impl Library {
    /// Stores a choice about the music of a book.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn choose_for_book(
        &self,
        book: &BookId,
        choice: &BookChoice,
    ) -> Result<(), LibraryError> {
        let mut writer = self.writer().await?;
        let (kind, record) = (Kind::Book, book.as_str());
        let tracks = match choice {
            BookChoice::Style(style) => {
                writer.set(kind, record, STYLE, style).await?;
                &[][..]
            }
            BookChoice::Lyrics(lyrics) => {
                writer.set(kind, record, LYRICS, lyrics).await?;
                &[][..]
            }
            BookChoice::Lock(track) => {
                writer.set(kind, record, LOCK, track).await?;
                track.as_slice()
            }
            BookChoice::SceneLock {
                start,
                end,
                place,
                track,
            } => {
                let lock = SceneLock {
                    place: place_inside(start, end, place),
                    track: track.clone(),
                };
                let scene = position(start)..position(end);
                replace(&mut writer, book, SCENE_LOCK, &scene, &lock).await?;
                track.as_slice()
            }
            BookChoice::SceneTags {
                start,
                end,
                place,
                correction,
            } => {
                let tag = SceneTag {
                    place: place_inside(start, end, place),
                    correction: correction.clone(),
                };
                let fields = format!("{SCENE_TAGS}{}/", correction.part().name());
                let scene = position(start)..position(end);
                replace(&mut writer, book, &fields, &scene, &tag).await?;
                &[][..]
            }
            BookChoice::Theme { place, theme } => {
                let field = format!("{THEME}{}", field_of(place));
                let value = Theme {
                    place: *place,
                    theme: theme.clone(),
                };
                writer.renew(kind, record, &field, &value).await?;
                match theme {
                    BookTheme::Tracks(tracks) => &tracks[..],
                    BookTheme::Automatic | BookTheme::Off => &[],
                }
            }
            BookChoice::Join { one, other } => {
                let join = Join {
                    one: *one.min(other),
                    other: *one.max(other),
                    is_joined: true,
                };
                if join.one != join.other {
                    writer.set(kind, record, &join.field(), &join).await?;
                }
                &[]
            }
            BookChoice::Separate { place } => {
                separate(&mut writer, book, place).await?;
                &[]
            }
        };
        for track in tracks {
            describe(&mut writer, track).await?;
        }
        writer.commit().await
    }

    /// Stores a theme that the app suggested and the person heard, so that it stays. What the person
    /// says about the character still comes first.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn keep_theme(
        &self,
        book: &BookId,
        place: &Locator,
        tracks: &[TrackId],
    ) -> Result<(), LibraryError> {
        let mut writer = self.writer().await?;
        let field = format!("{KEPT_THEME}{}", field_of(place));
        let theme = KeptTheme {
            place: *place,
            tracks: tracks.to_vec(),
        };
        writer
            .set(Kind::Book, book.as_str(), &field, &theme)
            .await?;
        for track in tracks {
            describe(&mut writer, track).await?;
        }
        writer.commit().await
    }

    /// What the person chose about the music of a book.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn book_choices(&self, book: &BookId) -> Result<BookChoices, LibraryError> {
        let rows = sqlx::query(
            "SELECT field, value FROM fields WHERE kind = ? AND record = ?
             ORDER BY clock DESC, device DESC, field",
        )
        .bind(Kind::Book.as_str())
        .bind(book.as_str())
        .fetch_all(&self.pool)
        .await?;
        let mut choices = BookChoices::default();
        for row in &rows {
            let value: &str = row.try_get("value")?;
            match row.try_get::<&str, _>("field")? {
                STYLE => choices.style = read_choice(value),
                LYRICS => choices.lyrics = read_choice(value).unwrap_or(false),
                LOCK => choices.lock = read_choice(value),
                field if field.starts_with(SCENE_LOCK) => {
                    if let Some(SceneLock {
                        place,
                        track: Some(track),
                    }) = read_choice(value)
                    {
                        choices.scene_locks.push((place, track));
                    }
                }
                field if field.starts_with(SCENE_TAGS) => {
                    let tag = read_choice::<SceneTag>(value).filter(InScene::has_value);
                    choices
                        .scene_tags
                        .extend(tag.map(|tag| (tag.place, tag.correction)));
                }
                field if field.starts_with(THEME) => {
                    let theme = read_choice::<Theme>(value);
                    choices
                        .themes
                        .extend(theme.map(|theme| (theme.place, theme.theme)));
                }
                field if field.starts_with(KEPT_THEME) => {
                    let theme = read_choice::<KeptTheme>(value);
                    choices
                        .kept_themes
                        .extend(theme.map(|theme| (theme.place, theme.tracks)));
                }
                field if field.starts_with(JOIN) => {
                    let join = read_choice::<Join>(value).filter(|join| join.is_joined);
                    choices
                        .joins
                        .extend(join.map(|join| (join.one, join.other)));
                }
                _ => {}
            }
        }
        Ok(choices)
    }
}

/// Stores a choice about a scene in place of the older ones about the same scene. `fields` is the
/// start of the names of all fields of this kind.
async fn replace<T: InScene>(
    writer: &mut Writer,
    book: &BookId,
    fields: &str,
    scene: &Range<(u32, u32)>,
    choice: &T,
) -> Result<(), LibraryError> {
    let (kind, record) = (Kind::Book, book.as_str());
    let rows = rows_with(writer, book, fields).await?;
    for row in &rows {
        if let Some(old) = read_choice::<T>(row.try_get("value")?)
            && old.has_value()
            && scene.contains(&position(&old.place()))
        {
            let field: &str = row.try_get("field")?;
            writer.set(kind, record, field, &old.emptied()).await?;
        }
    }
    if choice.has_value() {
        let field = format!("{fields}{}", field_of(&choice.place()));
        writer.set(kind, record, &field, choice).await?;
    }
    Ok(())
}

/// The fields of a book whose names start in the same way.
async fn rows_with(
    writer: &mut Writer,
    book: &BookId,
    fields: &str,
) -> Result<Vec<SqliteRow>, LibraryError> {
    let rows = sqlx::query(
        "SELECT field, value FROM fields WHERE kind = ? AND record = ? AND substr(field, 1, ?) = ?",
    )
    .bind(Kind::Book.as_str())
    .bind(book.as_str())
    .bind(i64::try_from(fields.len()).unwrap_or(i64::MAX))
    .bind(fields)
    .fetch_all(writer.connection())
    .await?;
    Ok(rows)
}

/// Ends every join that leads to a place. A character with joined names is known by the first place
/// of all of them, which is always an end of a join.
async fn separate(writer: &mut Writer, book: &BookId, place: &Locator) -> Result<(), LibraryError> {
    let mut joins = Vec::new();
    for row in &rows_with(writer, book, JOIN).await? {
        let join = read_choice::<Join>(row.try_get("value")?);
        joins.extend(join.filter(|join| join.is_joined));
    }
    let mut known = BTreeSet::from([*place]);
    loop {
        let is_known = |join: &Join| known.contains(&join.one) || known.contains(&join.other);
        let (found, rest): (Vec<_>, Vec<_>) = joins.into_iter().partition(is_known);
        if found.is_empty() {
            return Ok(());
        }
        joins = rest;
        for mut join in found {
            known.extend([join.one, join.other]);
            join.is_joined = false;
            writer
                .set(Kind::Book, book.as_str(), &join.field(), &join)
                .await?;
        }
    }
}

/// How the name of a field says a place.
fn field_of(place: &Locator) -> String {
    format!("{}/{}", place.section, place.offset)
}

/// The order of two places in a book.
fn position(place: &Locator) -> (u32, u32) {
    (place.section, place.offset)
}

/// The start of a scene, when a place is outside of it.
fn place_inside(start: &Locator, end: &Locator, place: &Locator) -> Locator {
    let is_inside = (position(start)..position(end)).contains(&position(place));
    if is_inside { *place } else { *start }
}
