//! What the analysis needs from the library, and what it gives back.

use std::path::PathBuf;

use readsonance_music::folder::FileProblem;
use readsonance_music::sound::SoundId;
use readsonance_music::vocabulary::{Tags, Vocals};
use readsonance_music::{METHOD, TrackAnalysis};
use sqlx::Row;

use crate::error::LibraryError;
use crate::music::identity::join_by_sound;
use crate::music::scan::problem_name;
use crate::music::tracks::{whole_path, words_around};
use crate::store::Library;

/// A file that the analysis has not heard.
#[derive(Clone, Debug, PartialEq)]
pub struct UnheardFile {
    /// The ID of the file.
    pub file: i64,
    /// Its place.
    pub path: PathBuf,
    /// The album, to spread the work over all of them.
    pub album: Option<String>,
    /// The length that the file says it has, in seconds.
    pub seconds: Option<f64>,
    /// What the title suggests.
    pub tags: Tags,
    /// What the words around the track say about its voice.
    pub vocals: Option<Vocals>,
}

impl Library {
    /// One file of each track that the analysis has not heard.
    ///
    /// # Errors
    ///
    /// The database fails or holds a wrong value.
    pub async fn unheard_files(&self) -> Result<Vec<UnheardFile>, LibraryError> {
        let rows = sqlx::query(
            "SELECT tracks.title, tracks.album, tracks.genre, tracks.lyrics, tracks.seconds,
             file.path, folder.path AS root, min(file.id) AS file
             FROM tracks
             JOIN music_files AS file
             ON file.track = tracks.id AND file.missing = 0 AND file.problem IS NULL
             JOIN music_folders AS folder ON folder.id = file.folder
             GROUP BY tracks.id
             HAVING NOT max(EXISTS (
                 SELECT 1 FROM track_analyses WHERE sound = file.sound AND method = ?))
             ORDER BY tracks.album, tracks.number, file.path",
        )
        .bind(METHOD)
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|row| {
                let words = words_around(row)?;
                Ok(UnheardFile {
                    file: row.try_get("file")?,
                    path: whole_path(row)?,
                    album: row.try_get("album")?,
                    seconds: row.try_get("seconds")?,
                    tags: words.tags,
                    vocals: words.vocals,
                })
            })
            .collect()
    }

    /// Stores which sound a file has. Files with the same sound become one track.
    ///
    /// Returns whether the analysis already heard this sound in another file.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn save_sound(&self, file: i64, sound: &SoundId) -> Result<bool, LibraryError> {
        let mut change = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        sqlx::query("UPDATE music_files SET sound = ? WHERE id = ?")
            .bind(sound.as_str())
            .bind(file)
            .execute(&mut *change)
            .await?;
        join_by_sound(&mut change, sound).await?;
        let is_heard = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM track_analyses WHERE sound = ? AND method = ?)",
        )
        .bind(sound.as_str())
        .bind(METHOD)
        .fetch_one(&mut *change)
        .await?;
        change.commit().await?;
        Ok(is_heard)
    }

    /// Stores what the analysis heard.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn save_track_analysis(
        &self,
        sound: &SoundId,
        analysis: &TrackAnalysis,
    ) -> Result<(), LibraryError> {
        sqlx::query(
            "INSERT OR REPLACE INTO track_analyses (sound, method, seconds, volume, signal, vector)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(sound.as_str())
        .bind(METHOD)
        .bind(analysis.seconds)
        .bind(analysis.volume)
        .bind(serde_json::to_string(&analysis.signal)?)
        .bind(analysis.vector.to_bytes())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Stores that a file has a problem that only a complete reading finds.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn save_file_problem(
        &self,
        file: i64,
        problem: FileProblem,
    ) -> Result<(), LibraryError> {
        sqlx::query("UPDATE music_files SET problem = ? WHERE id = ?")
            .bind(problem_name(problem)?)
            .bind(file)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
