//! What a person chooses about the music of a book. It travels between their devices.

use std::ops::Range;

use readsonance_book::Locator;
use readsonance_music::TagCorrection;
use readsonance_music::catalog::TrackId;
use readsonance_music::vocabulary::Style;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sqlx::Row;

use crate::changes::{Kind, Writer, read_choice};
use crate::error::LibraryError;
use crate::id::BookId;
use crate::music::describe;
use crate::store::Library;

const STYLE: &str = "style";
const LYRICS: &str = "lyrics";
const LOCK: &str = "lock";
/// The start of the name of each field with the track of a scene. The place follows.
const SCENE_LOCK: &str = "scene-lock/";
/// The start of the name of each field with a tag of a scene. The part and the place follow.
const SCENE_TAGS: &str = "scene-tags/";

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
        let track = match choice {
            BookChoice::Style(style) => {
                writer.set(kind, record, STYLE, style).await?;
                None
            }
            BookChoice::Lyrics(lyrics) => {
                writer.set(kind, record, LYRICS, lyrics).await?;
                None
            }
            BookChoice::Lock(track) => {
                writer.set(kind, record, LOCK, track).await?;
                track.as_ref()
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
                track.as_ref()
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
                None
            }
        };
        if let Some(track) = track {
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
    let rows = sqlx::query(
        "SELECT field, value FROM fields WHERE kind = ? AND record = ? AND substr(field, 1, ?) = ?",
    )
    .bind(kind.as_str())
    .bind(record)
    .bind(i64::try_from(fields.len()).unwrap_or(i64::MAX))
    .bind(fields)
    .fetch_all(writer.connection())
    .await?;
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
        let Locator {
            section, offset, ..
        } = choice.place();
        let field = format!("{fields}{section}/{offset}");
        writer.set(kind, record, &field, choice).await?;
    }
    Ok(())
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
