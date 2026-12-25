//! The other devices of the person.

use sqlx::Row;
use sqlx::sqlite::SqliteRow;

use crate::error::LibraryError;
use crate::id::{DeviceId, Fingerprint};
use crate::store::Library;

/// The most devices of one person.
pub const MOST_PEERS: usize = 16;
/// The most characters in the name of a device.
const LONGEST_NAME: usize = 60;

/// Another device of the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
    /// The device.
    pub device: DeviceId,
    /// Its name.
    pub name: String,
    /// The hash of its certificate.
    pub fingerprint: Fingerprint,
    /// Where it was the last time.
    pub address: Option<String>,
    /// The last revision of that device that this one has.
    pub cursor: u64,
    /// When both had the same data, in milliseconds since 1970.
    pub synced: Option<u64>,
}

/// The name of a device without control characters, and not too long.
pub fn device_name(text: &str) -> String {
    let clean: String = text
        .chars()
        .filter(|character| !character.is_control())
        .take(LONGEST_NAME)
        .collect();
    clean.trim().to_owned()
}

impl Library {
    /// The other devices, by name.
    ///
    /// # Errors
    ///
    /// The database fails or holds a wrong value.
    pub async fn peers(&self) -> Result<Vec<Peer>, LibraryError> {
        let rows = sqlx::query("SELECT * FROM peers ORDER BY name, device")
            .fetch_all(&self.pool)
            .await?;
        rows.iter().map(peer).collect()
    }

    /// Trusts a device from now on. One that was known before starts again from the beginning,
    /// because it can have lost its data.
    ///
    /// # Errors
    ///
    /// There are too many devices, or the database fails.
    pub async fn add_peer(
        &self,
        device: &DeviceId,
        name: &str,
        fingerprint: &Fingerprint,
    ) -> Result<(), LibraryError> {
        let mut change = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        sqlx::query("DELETE FROM peers WHERE device = ? OR fingerprint = ?")
            .bind(device.as_str())
            .bind(fingerprint.as_str())
            .execute(&mut *change)
            .await?;
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM peers")
            .fetch_one(&mut *change)
            .await?;
        if usize::try_from(count).unwrap_or(usize::MAX) >= MOST_PEERS {
            return Err(LibraryError::TooManyPeers { limit: MOST_PEERS });
        }
        sqlx::query("INSERT INTO peers (device, name, fingerprint) VALUES (?, ?, ?)")
            .bind(device.as_str())
            .bind(device_name(name))
            .bind(fingerprint.as_str())
            .execute(&mut *change)
            .await?;
        change.commit().await?;
        Ok(())
    }

    /// Stops trusting a device. What came from it stays.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn remove_peer(&self, device: &DeviceId) -> Result<(), LibraryError> {
        sqlx::query("DELETE FROM peers WHERE device = ?")
            .bind(device.as_str())
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Remembers the name of a device and where it was.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn found_peer(
        &self,
        device: &DeviceId,
        name: &str,
        address: Option<&str>,
    ) -> Result<(), LibraryError> {
        sqlx::query("UPDATE peers SET name = ?, address = coalesce(?, address) WHERE device = ?")
            .bind(device_name(name))
            .bind(address)
            .bind(device.as_str())
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Remembers that a device has the same data as this one now.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn synced_with(&self, device: &DeviceId) -> Result<(), LibraryError> {
        sqlx::query("UPDATE peers SET synced = ? WHERE device = ?")
            .bind(self.time.now().cast_signed())
            .bind(device.as_str())
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

fn peer(row: &SqliteRow) -> Result<Peer, LibraryError> {
    Ok(Peer {
        device: DeviceId::try_from(row.try_get::<String, _>("device")?)
            .map_err(|_| LibraryError::Value("device"))?,
        name: row.try_get("name")?,
        fingerprint: Fingerprint::try_from(row.try_get::<String, _>("fingerprint")?)
            .map_err(|_| LibraryError::Value("fingerprint"))?,
        address: row.try_get("address")?,
        cursor: row.try_get::<i64, _>("cursor")?.cast_unsigned(),
        synced: row
            .try_get::<Option<i64>, _>("synced")?
            .map(i64::cast_unsigned),
    })
}
