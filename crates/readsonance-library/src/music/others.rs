//! Finds the tracks of this device that another device knows under another ID.

use std::collections::BTreeMap;

use readsonance_music::catalog::TrackId;
use sqlx::Row;

use crate::changes::Kind;
use crate::error::LibraryError;
use crate::store::Library;

use super::corrections::{IDENTITY, SECONDS, SOUNDS};
use super::identity::SAME_LENGTH;

/// The track of this device for each ID that another device gave to the same recording.
#[derive(Debug, Default)]
pub(super) struct OtherIds(BTreeMap<TrackId, TrackId>);

impl OtherIds {
    /// The ID on this device, or the same one when it is not known under another.
    pub(super) fn here(&self, id: TrackId) -> TrackId {
        self.0.get(&id).cloned().unwrap_or(id)
    }

    /// The other IDs of each track of this device.
    pub(super) fn by_track(self) -> BTreeMap<TrackId, Vec<TrackId>> {
        let mut others = BTreeMap::<TrackId, Vec<TrackId>>::new();
        for (other, here) in self.0 {
            others.entry(here).or_default().push(other);
        }
        others
    }
}

impl Library {
    /// Finds the same recordings by the sound of a file, or else by the texts and the length.
    pub(super) async fn other_ids(&self) -> Result<OtherIds, LibraryError> {
        // The later rows win, so the sound comes last.
        let rows = sqlx::query(
            "SELECT other.record, tracks.id, 0 AS by_sound
             FROM fields AS other
             JOIN fields AS length
               ON length.kind = other.kind AND length.record = other.record AND length.field = ?3
             JOIN tracks ON tracks.identity = json_extract(other.value, '$')
             WHERE other.kind = ?1 AND other.field = ?2
             AND abs(tracks.seconds - json_extract(length.value, '$')) <= ?4
             AND NOT EXISTS (SELECT 1 FROM tracks WHERE id = other.record)
             UNION ALL
             SELECT other.record, file.track, 1
             FROM fields AS other, json_each(other.value) AS sound
             JOIN music_files AS file ON file.sound = sound.value AND file.track IS NOT NULL
             WHERE other.kind = ?1 AND other.field = ?5
             AND NOT EXISTS (SELECT 1 FROM tracks WHERE id = other.record)
             ORDER BY 3, 1, 2 DESC",
        )
        .bind(Kind::Track.as_str())
        .bind(IDENTITY)
        .bind(SECONDS)
        .bind(SAME_LENGTH)
        .bind(SOUNDS)
        .fetch_all(&self.pool)
        .await?;
        let mut ids = BTreeMap::new();
        for row in &rows {
            let other = TrackId::try_from(row.try_get::<String, _>(0)?);
            let here = TrackId::try_from(row.try_get::<String, _>(1)?);
            if let (Ok(other), Ok(here)) = (other, here) {
                ids.insert(other, here);
            }
        }
        Ok(OtherIds(ids))
    }
}
