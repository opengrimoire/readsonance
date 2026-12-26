use std::path::{Path, PathBuf};

use readsonance_music::storage::storage;
use sqlx::Row;

use crate::error::LibraryError;
use crate::music::identity::remove_empty_tracks;
use crate::store::Library;

/// A folder with music that the person chose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MusicFolder {
    /// The ID on this device.
    pub id: i64,
    /// Its place.
    pub path: PathBuf,
}

impl Library {
    /// The folders with music, by path.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn music_folders(&self) -> Result<Vec<MusicFolder>, LibraryError> {
        let rows = sqlx::query("SELECT id, path FROM music_folders ORDER BY path")
            .fetch_all(&self.pool)
            .await?;
        rows.iter()
            .map(|row| {
                Ok(MusicFolder {
                    id: row.try_get("id")?,
                    path: PathBuf::from(row.try_get::<String, _>("path")?),
                })
            })
            .collect()
    }

    /// Adds a folder. The next scan reads it. A folder inside of one that is already here changes
    /// nothing, and a folder around others takes their files.
    ///
    /// # Errors
    ///
    /// The path is not a folder that the app can read, or the database fails.
    pub async fn add_music_folder(&self, path: &Path) -> Result<(), LibraryError> {
        let unusable = |source| LibraryError::Io {
            path: path.to_owned(),
            source,
        };
        let path = std::path::absolute(path).map_err(unusable)?;
        let folder = path.clone();
        tokio::task::spawn_blocking(move || storage().list(&folder).map(drop))
            .await?
            .map_err(unusable)?;
        let text = path.to_str().ok_or(LibraryError::FolderName)?;
        let _changing = self.music.change().await;
        let folders = self.music_folders().await?;
        if folders.iter().any(|folder| path.starts_with(&folder.path)) {
            return Ok(());
        }
        let mut change = self.pool.begin().await?;
        let id = sqlx::query("INSERT INTO music_folders (path) VALUES (?)")
            .bind(text)
            .execute(&mut *change)
            .await?
            .last_insert_rowid();
        for inner in folders {
            let Ok(between) = inner.path.strip_prefix(&path) else {
                continue;
            };
            let mut start = String::new();
            for name in between {
                start.push_str(name.to_str().ok_or(LibraryError::FolderName)?);
                start.push('/');
            }
            sqlx::query("UPDATE music_files SET folder = ?, path = ? || path WHERE folder = ?")
                .bind(id)
                .bind(start)
                .bind(inner.id)
                .execute(&mut *change)
                .await?;
            sqlx::query("DELETE FROM music_folders WHERE id = ?")
                .bind(inner.id)
                .execute(&mut *change)
                .await?;
        }
        change.commit().await?;
        Ok(())
    }

    /// Forgets a folder and its files. The files themselves stay as they are. What the analysis
    /// heard stays too, so the folder can come back without another analysis.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn remove_music_folder(&self, id: i64) -> Result<(), LibraryError> {
        let _changing = self.music.change().await;
        let mut change = self.pool.begin().await?;
        sqlx::query("DELETE FROM music_folders WHERE id = ?")
            .bind(id)
            .execute(&mut *change)
            .await?;
        remove_empty_tracks(&mut change).await?;
        change.commit().await?;
        Ok(())
    }
}
