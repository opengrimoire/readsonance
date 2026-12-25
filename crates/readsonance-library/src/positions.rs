use readsonance_book::Locator;
use sqlx::Row;

use crate::changes::{Kind, json_column};
use crate::clock::Clock;
use crate::error::LibraryError;
use crate::id::{BookId, DeviceId};
use crate::store::Library;

/// Where one device is in a book.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Position {
    /// The device.
    pub device: DeviceId,
    /// The place.
    pub locator: Locator,
    /// When the person was there.
    pub clock: Clock,
}

pub(crate) const LOCATOR: &str = "locator";

/// Each device has its own record, so the place of one never hides the place of another.
fn record(book: &BookId, device: &DeviceId) -> String {
    format!("{book}/{device}")
}

impl Library {
    /// Stores where this device is in a book.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn save_position(
        &self,
        book: &BookId,
        locator: &Locator,
    ) -> Result<(), LibraryError> {
        let mut writer = self.writer().await?;
        writer
            .set(
                Kind::Position,
                &record(book, &self.device),
                LOCATOR,
                locator,
            )
            .await?;
        writer.commit().await
    }

    /// The last place of each device in a book, the most recent first.
    ///
    /// # Errors
    ///
    /// The database fails or holds a wrong value.
    pub async fn positions(&self, book: &BookId) -> Result<Vec<Position>, LibraryError> {
        let rows = sqlx::query(
            "SELECT value, clock, device FROM fields
             WHERE kind = ? AND field = ? AND substr(record, 1, 64) = ?
             ORDER BY clock DESC",
        )
        .bind(Kind::Position.as_str())
        .bind(LOCATOR)
        .bind(book.as_str())
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|row| {
                Ok(Position {
                    device: DeviceId::try_from(row.try_get::<String, _>("device")?)
                        .map_err(|_| LibraryError::Value("device"))?,
                    locator: json_column(row, "value")?.ok_or(LibraryError::Value("value"))?,
                    clock: Clock::from_sql(row.try_get("clock")?),
                })
            })
            .collect()
    }
}
