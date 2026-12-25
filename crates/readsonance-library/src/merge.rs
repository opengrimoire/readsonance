//! Joins the changes of another device of the person with those of this one.
//!
//! The rule of [`Version`] gives the same answer on every device, in any order and any number of
//! times. So a device only has to say how far it has read, and nothing breaks when a connection
//! ends in the middle.

use std::collections::BTreeSet;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::Row;
use sqlx::sqlite::SqliteRow;

use crate::changes::{Change, Kind};
use crate::clock::Clock;
use crate::error::LibraryError;
use crate::id::{BookId, DeviceId};
use crate::store::Library;
use crate::{book_choices, books, music, positions};

/// How far ahead of this device a change can be, in milliseconds. One from the far future would win
/// against everything that the person does until then.
pub const MOST_AHEAD: u64 = 10 * 60 * 1000;
/// The most changes in a page.
pub const PAGE_CHANGES: usize = 1_000;
/// The size of the values where a page ends, in bytes.
const PAGE_BYTES: usize = 1 << 20;
/// The longest value, in bytes. The longest useful one is a theme with all its tracks.
const LONGEST_VALUE: usize = 16 * 1024;
/// The most fields of a library. A person with thousands of books needs far fewer.
const MOST_FIELDS: i64 = 1_000_000;

/// Some changes of a device, in the order in which it got them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    /// The changes.
    pub changes: Vec<Change>,
    /// The revision to ask for next.
    pub next: u64,
    /// Whether there are more.
    pub more: bool,
}

/// What came of the changes of another device.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Merged {
    /// The books with a new choice or a new place, and those that the person removed.
    pub books: BTreeSet<BookId>,
    /// Whether something about a track is new.
    pub tracks: bool,
    /// How many changes were new here.
    pub accepted: u64,
    /// The changes that make no sense in this version of the app. They are not stored.
    pub refused: usize,
}

impl Merged {
    /// Whether nothing came of the changes.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Adds the result of another page.
    pub fn add(&mut self, other: Self) {
        self.books.extend(other.books);
        self.tracks |= other.tracks;
        self.accepted += other.accepted;
        self.refused += other.refused;
    }
}

/// One version of a field. The greatest one wins: the latest, then the one of the greater device,
/// and then the greater value. Only a damaged device writes two values at the same moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Version<'field> {
    pub(crate) clock: Clock,
    pub(crate) device: &'field str,
    /// The JSON text of the value, in the form in which this app writes it.
    pub(crate) value: &'field str,
}

impl Library {
    /// The changes after a revision of this device, the oldest first. A revision that this device
    /// does not have yet comes from data that it lost, so everything counts as new.
    ///
    /// # Errors
    ///
    /// The database fails or holds a wrong value.
    pub async fn changes_since(&self, revision: u64) -> Result<Page, LibraryError> {
        let mut read = self.pool.begin().await?;
        let last: i64 = sqlx::query_scalar("SELECT revision FROM this_device")
            .fetch_one(&mut *read)
            .await?;
        let start = i64::try_from(revision)
            .ok()
            .filter(|revision| *revision <= last)
            .unwrap_or(0);
        let rows = sqlx::query(
            "SELECT kind, record, field, value, clock, device, revision FROM fields
             WHERE revision > ? ORDER BY revision LIMIT ?",
        )
        .bind(start)
        .bind(i64::try_from(PAGE_CHANGES + 1).unwrap_or(i64::MAX))
        .fetch_all(&mut *read)
        .await?;
        let mut page = Page {
            next: last.cast_unsigned(),
            ..Page::default()
        };
        let mut bytes = 0;
        let mut read_until = start;
        for row in &rows {
            if page.changes.len() == PAGE_CHANGES || bytes >= PAGE_BYTES {
                page.more = true;
                page.next = read_until.cast_unsigned();
                break;
            }
            bytes += row.try_get::<&str, _>("value")?.len();
            page.changes.push(change_of(row)?);
            read_until = row.try_get("revision")?;
        }
        Ok(page)
    }

    /// Stores the changes of another device that win against those of this one, and how far this
    /// device has read the other one. Both happen or none.
    ///
    /// # Errors
    ///
    /// A change comes from the future, there are too many, the person does not trust the device any
    /// more, or the database fails. Then nothing is stored.
    pub async fn merge(&self, peer: &DeviceId, page: Page) -> Result<Merged, LibraryError> {
        let latest = self.time.now().saturating_add(MOST_AHEAD);
        let is_ahead = |change: &Change| change.clock.milliseconds() > latest;
        if page.changes.iter().any(is_ahead) {
            return Err(LibraryError::FromTheFuture);
        }
        let mut writer = self.writer().await?;
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM fields")
            .fetch_one(writer.connection())
            .await?;
        let new = i64::try_from(page.changes.len()).unwrap_or(i64::MAX);
        if count.saturating_add(new) > MOST_FIELDS {
            return Err(LibraryError::TooManyChanges { limit: MOST_FIELDS });
        }
        let mut merged = Merged::default();
        for change in &page.changes {
            let Some(value) = checked(change) else {
                merged.refused += 1;
                continue;
            };
            if !writer.receive(change, &value).await? {
                continue;
            }
            merged.accepted += 1;
            match change.kind {
                Kind::Book | Kind::Position => {
                    let book = change.record.get(..64).unwrap_or_default().to_owned();
                    merged.books.extend(BookId::try_from(book));
                }
                Kind::Track => merged.tracks = true,
            }
        }
        let known = sqlx::query("UPDATE peers SET cursor = ? WHERE device = ?")
            .bind(page.next.cast_signed())
            .bind(peer.as_str())
            .execute(writer.connection())
            .await?;
        if known.rows_affected() == 0 {
            return Err(LibraryError::UnknownPeer);
        }
        writer.commit().await?;
        Ok(merged)
    }

    /// Gives the time of now to the changes from the far future, which a wrong time of this device
    /// made. Without this, no other device accepts them. The caller first makes sure that the time
    /// is right now.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn repair_clock(&self) -> Result<(), LibraryError> {
        let mut writer = self.writer().await?;
        writer.repair(MOST_AHEAD).await?;
        writer.commit().await
    }
}

/// Reads a change from its columns.
fn change_of(row: &SqliteRow) -> Result<Change, LibraryError> {
    let kind: &str = row.try_get("kind")?;
    Ok(Change {
        kind: Kind::from_name(kind).ok_or(LibraryError::Value("kind"))?,
        record: row.try_get("record")?,
        field: row.try_get("field")?,
        value: serde_json::from_str(row.try_get("value")?)
            .map_err(|_| LibraryError::Value("value"))?,
        clock: Clock::from_sql(row.try_get("clock")?),
        device: DeviceId::try_from(row.try_get::<String, _>("device")?)
            .map_err(|_| LibraryError::Value("device"))?,
    })
}

/// The text of the value of a change, in the form in which this app writes it. Nothing when the
/// change makes no sense here.
fn checked(change: &Change) -> Option<String> {
    let (field, value) = (change.field.as_str(), &change.value);
    let text = match change.kind {
        Kind::Book => {
            BookId::try_from(change.record.clone()).ok()?;
            books::checked(field, value).or_else(|| book_choices::checked(field, value))
        }
        Kind::Position => positions::checked(change),
        Kind::Track => music::checked(&change.record, field, value),
    };
    text.filter(|text| text.len() <= LONGEST_VALUE)
}

/// A value of the type `T`, in the form in which this app writes it, if it is good.
pub(crate) fn rewritten<T: Serialize + DeserializeOwned>(
    value: &Value,
    is_good: impl FnOnce(&T) -> bool,
) -> Option<String> {
    let value = T::deserialize(value).ok().filter(is_good)?;
    serde_json::to_string(&value).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_latest_wins_and_then_the_device_and_then_the_value() {
        let version = |time, device, value| Version {
            clock: Clock::after(Clock::default(), time),
            device,
            value,
        };
        assert!(version(2, "a", "1") > version(1, "b", "2"));
        assert!(version(1, "b", "1") > version(1, "a", "2"));
        assert!(version(1, "a", "2") > version(1, "a", "1"));
        assert_eq!(version(1, "a", "1"), version(1, "a", "1"));
    }
}
