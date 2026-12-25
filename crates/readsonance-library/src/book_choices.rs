//! What a person chooses about the music of a book. It travels between their devices.

use readsonance_book::Locator;
use readsonance_music::catalog::TrackId;
use readsonance_music::vocabulary::Style;
use serde::{Deserialize, Serialize};
use sqlx::Row;

use crate::changes::{Kind, read_choice};
use crate::error::LibraryError;
use crate::id::BookId;
use crate::music::describe;
use crate::store::Library;

const STYLE: &str = "style";
const LYRICS: &str = "lyrics";
const LOCK: &str = "lock";
/// The start of the name of each field with the track of a scene.
const SCENE_LOCK: &str = "scene-lock/";

/// One choice about the music of a book.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
}

/// Everything that a person chose about the music of a book.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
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
}

#[derive(Debug, Serialize, Deserialize)]
struct SceneLock {
    place: Locator,
    track: Option<TrackId>,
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
                let scene = position(start)..position(end);
                let rows = sqlx::query(
                    "SELECT field, value FROM fields
                     WHERE kind = ? AND record = ? AND substr(field, 1, ?) = ?",
                )
                .bind(kind.as_str())
                .bind(record)
                .bind(i64::try_from(SCENE_LOCK.len()).unwrap_or(i64::MAX))
                .bind(SCENE_LOCK)
                .fetch_all(writer.connection())
                .await?;
                for row in &rows {
                    let field: &str = row.try_get("field")?;
                    if let Some(old) = read_choice::<SceneLock>(row.try_get("value")?)
                        && old.track.is_some()
                        && scene.contains(&position(&old.place))
                    {
                        let empty = SceneLock { track: None, ..old };
                        writer.set(kind, record, field, &empty).await?;
                    }
                }
                if track.is_some() {
                    let is_inside = scene.contains(&position(place));
                    let place = if is_inside { *place } else { *start };
                    let field = format!("{SCENE_LOCK}{}/{}", place.section, place.offset);
                    let lock = SceneLock {
                        place,
                        track: track.clone(),
                    };
                    writer.set(kind, record, &field, &lock).await?;
                }
                track.as_ref()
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
                _ => {}
            }
        }
        Ok(choices)
    }
}

/// The order of two places in a book.
fn position(place: &Locator) -> (u32, u32) {
    (place.section, place.offset)
}
