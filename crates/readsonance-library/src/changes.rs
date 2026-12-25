//! The changes that a person makes, and how two versions of a field become one.

use serde::{Deserialize, Serialize};
use sqlx::{Row, Sqlite, Transaction, sqlite::SqliteRow};

use crate::clock::Clock;
use crate::error::LibraryError;
use crate::id::DeviceId;
use crate::store::Library;

/// What a record is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// A book: its title, authors and language, the choices about its music, and whether the person
    /// removed it.
    Book,
    /// The place of one device in one book.
    Position,
    /// A track: what the person says about it, and the texts that find it on another device.
    Track,
}

impl Kind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Book => "book",
            Self::Position => "position",
            Self::Track => "track",
        }
    }
}

/// The value of one field of one record, and who wrote it when.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Change {
    /// What the record is.
    pub kind: Kind,
    /// The ID of the record.
    pub record: String,
    /// The name of the field.
    pub field: String,
    /// The value.
    pub value: serde_json::Value,
    /// When the value was written.
    pub clock: Clock,
    /// The device that wrote it. It decides when two clocks are equal.
    pub device: DeviceId,
}

/// A write that gives each of its changes the next clock and the next revision.
pub(crate) struct Writer {
    transaction: Transaction<'static, Sqlite>,
    device: DeviceId,
    now: u64,
    clock: Clock,
    revision: i64,
}

impl Writer {
    /// Writes a field, unless it already has this value.
    pub(crate) async fn set(
        &mut self,
        kind: Kind,
        record: &str,
        field: &str,
        value: &impl Serialize,
    ) -> Result<(), LibraryError> {
        let value = serde_json::to_string(value)?;
        let known: Option<String> = sqlx::query_scalar(
            "SELECT value FROM fields WHERE kind = ? AND record = ? AND field = ?",
        )
        .bind(kind.as_str())
        .bind(record)
        .bind(field)
        .fetch_optional(&mut *self.transaction)
        .await?;
        if known.as_deref() == Some(value.as_str()) {
            return Ok(());
        }
        self.write(kind, record, field, value).await
    }

    /// Writes a field with the time of now, even when it has this value. It is for fields that are
    /// about the same thing, where the newest one counts.
    pub(crate) async fn renew(
        &mut self,
        kind: Kind,
        record: &str,
        field: &str,
        value: &impl Serialize,
    ) -> Result<(), LibraryError> {
        let value = serde_json::to_string(value)?;
        self.write(kind, record, field, value).await
    }

    async fn write(
        &mut self,
        kind: Kind,
        record: &str,
        field: &str,
        value: String,
    ) -> Result<(), LibraryError> {
        self.clock = Clock::after(self.clock, self.now);
        self.revision += 1;
        sqlx::query(
            "INSERT OR REPLACE INTO fields (kind, record, field, value, clock, device, revision)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(kind.as_str())
        .bind(record)
        .bind(field)
        .bind(value)
        .bind(self.clock.to_sql())
        .bind(self.device.as_str())
        .bind(self.revision)
        .execute(&mut *self.transaction)
        .await?;
        Ok(())
    }

    /// The transaction, for tables that never travel.
    pub(crate) fn connection(&mut self) -> &mut sqlx::SqliteConnection {
        &mut self.transaction
    }

    pub(crate) async fn commit(mut self) -> Result<(), LibraryError> {
        sqlx::query("UPDATE this_device SET clock = ?, revision = ?")
            .bind(self.clock.to_sql())
            .bind(self.revision)
            .execute(&mut *self.transaction)
            .await?;
        self.transaction.commit().await?;
        Ok(())
    }
}

impl Library {
    /// Starts a write. Only one can run at a time.
    pub(crate) async fn writer(&self) -> Result<Writer, LibraryError> {
        let mut transaction = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let row = sqlx::query("SELECT clock, revision FROM this_device")
            .fetch_one(&mut *transaction)
            .await?;
        Ok(Writer {
            clock: Clock::from_sql(row.try_get("clock")?),
            revision: row.try_get("revision")?,
            transaction,
            device: self.device.clone(),
            now: self.time.now(),
        })
    }
}

/// Reads the JSON value of a column.
pub(crate) fn json_column<T: serde::de::DeserializeOwned>(
    row: &SqliteRow,
    column: &'static str,
) -> Result<Option<T>, LibraryError> {
    let text: Option<String> = row.try_get(column)?;
    text.map(|text| serde_json::from_str(&text).map_err(|_| LibraryError::Value(column)))
        .transpose()
}

/// A choice of the person. A value that another version of the app wrote in another form counts as
/// no choice, so it never stops the rest.
pub(crate) fn read_choice<T: serde::de::DeserializeOwned>(value: &str) -> Option<T> {
    serde_json::from_str::<Option<T>>(value).ok().flatten()
}
