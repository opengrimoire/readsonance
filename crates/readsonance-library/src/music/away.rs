//! The tracks that the person chose and that this device cannot play, because their files are on
//! another device or are gone.

use std::collections::{BTreeMap, BTreeSet};

use readsonance_music::catalog::TrackId;
use readsonance_music::guess;
use sqlx::Row;

use crate::changes::{Kind, read_choice};
use crate::error::LibraryError;
use crate::store::Library;

use super::corrections::{ALBUM, ARTIST, SECONDS, TITLE};
use super::tracks::LocalTrack;
use super::videos::VIDEO;

/// The most tracks of this kind. A person chooses them one by one or by albums.
const MOST_AWAY: usize = 10_000;

impl Library {
    /// The tracks that the person chose on any device and that have no file or video here, by ID.
    /// Their texts say which other music is near them.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn away_tracks(&self) -> Result<Vec<LocalTrack>, LibraryError> {
        let here: BTreeSet<String> = sqlx::query_scalar(
            "SELECT DISTINCT track FROM music_files
             WHERE track IS NOT NULL AND missing = 0 AND problem IS NULL",
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .collect();
        let others = self.other_ids().await?;
        let rows = sqlx::query(
            "SELECT title.record, title.value AS title, artist.value AS artist,
             album.value AS album, seconds.value AS seconds
             FROM fields AS title
             LEFT JOIN fields AS artist ON artist.kind = title.kind
             AND artist.record = title.record AND artist.field = ?3
             LEFT JOIN fields AS album ON album.kind = title.kind
             AND album.record = title.record AND album.field = ?4
             LEFT JOIN fields AS seconds ON seconds.kind = title.kind
             AND seconds.record = title.record AND seconds.field = ?5
             WHERE title.kind = ?1 AND title.field = ?2 AND NOT EXISTS (
                 SELECT 1 FROM fields AS video WHERE video.kind = title.kind
                 AND video.record = title.record AND video.field = ?6
                 AND video.value <> 'null'
             )
             ORDER BY title.record",
        )
        .bind(Kind::Track.as_str())
        .bind(TITLE)
        .bind(ARTIST)
        .bind(ALBUM)
        .bind(SECONDS)
        .bind(VIDEO)
        .fetch_all(&self.pool)
        .await?;
        let mut away = BTreeMap::<TrackId, LocalTrack>::new();
        for row in &rows {
            let Ok(record) = TrackId::try_from(row.try_get::<String, _>("record")?) else {
                continue;
            };
            let id = others.here(record.clone());
            if here.contains(id.as_str()) {
                continue;
            }
            if let Some(known) = away.get_mut(&id) {
                known.others.push(record);
                continue;
            }
            let Some(title) = read_choice::<String>(row.try_get("title")?) else {
                continue;
            };
            if away.len() == MOST_AWAY {
                break;
            }
            let text = |column| -> Result<Option<String>, LibraryError> {
                let value: Option<&str> = row.try_get(column)?;
                Ok(value.and_then(read_choice))
            };
            let album = text("album")?;
            let seconds: Option<&str> = row.try_get("seconds")?;
            let track = LocalTrack {
                words: guess(&title, album.as_deref()),
                others: (record != id).then_some(record).into_iter().collect(),
                id: id.clone(),
                title,
                artist: text("artist")?,
                album,
                number: None,
                recording: None,
                seconds: seconds.and_then(read_choice),
                files: Vec::new(),
                heard: None,
            };
            away.insert(id, track);
        }
        Ok(away.into_values().collect())
    }
}
