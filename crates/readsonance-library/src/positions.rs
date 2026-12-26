use readsonance_book::Locator;
use sqlx::Row;

use crate::books::FORGOTTEN;
use crate::changes::{Change, Kind, read_choice};
use crate::clock::Clock;
use crate::error::LibraryError;
use crate::id::{BookId, DeviceId};
use crate::merge::rewritten;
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

/// The field with the place.
pub(crate) const LOCATOR: &str = "locator";

/// Each device has its own record, so the place of one never hides the place of another.
fn record(book: &BookId, device: &DeviceId) -> String {
    format!("{book}/{device}")
}

/// The text of the place that another device sent, if it is its own place.
pub(crate) fn checked(change: &Change) -> Option<String> {
    let (book, device) = change.record.split_once('/')?;
    BookId::try_from(book.to_owned()).ok()?;
    if change.field != LOCATOR || device != change.device.as_str() {
        return None;
    }
    rewritten::<Locator>(&change.value, |_| true)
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
        // Opening a book is not reading it, so the same place keeps its time. A place from before the
        // person removed the book is not here.
        let positions = self.positions(book).await?;
        let is_same = |known: &Position| known.device == self.device && known.locator == *locator;
        if positions.iter().any(is_same) {
            return Ok(());
        }
        let mut writer = self.writer().await?;
        writer
            .renew(
                Kind::Position,
                &record(book, &self.device),
                LOCATOR,
                locator,
            )
            .await?;
        writer.commit().await
    }

    /// The last place of each device in a book since the person removed it, the most recent first.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn positions(&self, book: &BookId) -> Result<Vec<Position>, LibraryError> {
        let rows = sqlx::query(
            "SELECT value, clock, device FROM fields
             WHERE kind = ?1 AND field = ?2 AND substr(record, 1, 64) = ?3
             AND clock > coalesce(
                 (SELECT clock FROM fields WHERE kind = ?4 AND record = ?3 AND field = ?5), -1)
             ORDER BY clock DESC, device DESC",
        )
        .bind(Kind::Position.as_str())
        .bind(LOCATOR)
        .bind(book.as_str())
        .bind(Kind::Book.as_str())
        .bind(FORGOTTEN)
        .fetch_all(&self.pool)
        .await?;
        let mut positions = Vec::with_capacity(rows.len());
        for row in &rows {
            let device = DeviceId::try_from(row.try_get::<String, _>("device")?);
            // One place that makes no sense does not hide the others.
            if let (Ok(device), Some(locator)) = (device, read_choice(row.try_get("value")?)) {
                positions.push(Position {
                    device,
                    locator,
                    clock: Clock::from_sql(row.try_get("clock")?),
                });
            }
        }
        Ok(positions)
    }

    /// The place where the person read last on another device, if it is after `end` and more recent
    /// than the place on this one.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn place_elsewhere(
        &self,
        book: &BookId,
        end: Option<&Locator>,
    ) -> Result<Option<Position>, LibraryError> {
        let positions = self.positions(book).await?;
        // The most recent places come first.
        let mut recent = positions
            .into_iter()
            .take_while(|position| position.device != self.device);
        let is_after = |place: &Locator| {
            end.is_none_or(|end| (place.section, place.offset) > (end.section, end.offset))
        };
        Ok(recent.find(|position| is_after(&position.locator)))
    }
}
