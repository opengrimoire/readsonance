use std::path::{Path, PathBuf};

use readsonance_music::catalog::TrackId;
use readsonance_music::folder::{FileProblem, path_in};
use readsonance_music::vocabulary::Vocals;
use readsonance_music::{Guess, METHOD, SoundVector, TrackAnalysis, TrackTags, guess};
use serde::Serialize;
use sqlx::Row;
use sqlx::sqlite::SqliteRow;

use crate::changes::json_column;
use crate::error::LibraryError;
use crate::music::scan::problem_from;
use crate::store::Library;

/// How many tracks one query reads. Each one has a vector, so they do not come all at once.
const PAGE: i64 = 500;

/// A track of the person. It has at least one file on this device, unless it is away.
#[derive(Clone, Debug, PartialEq)]
pub struct LocalTrack {
    /// The ID. A track of the catalog has another one.
    pub id: TrackId,
    /// The IDs that other devices of the person gave to the same recording.
    pub others: Vec<TrackId>,
    /// The title in the file, or else the name of the file.
    pub title: String,
    /// Who made it.
    pub artist: Option<String>,
    /// The album in the file, or else the name of the folder.
    pub album: Option<String>,
    /// The number of the track in its album.
    pub number: Option<u32>,
    /// The recording in MusicBrainz, when the file has it.
    pub recording: Option<String>,
    /// The length in seconds, if it is known.
    pub seconds: Option<f64>,
    /// The files that can play. None, when the track is away.
    pub files: Vec<i64>,
    /// What the words around the track suggest.
    pub words: Guess,
    /// What the analysis heard. Nothing until it reaches the track.
    pub heard: Option<HeardTrack>,
}

/// What the analysis heard in a track.
#[derive(Clone, Debug, PartialEq)]
pub struct HeardTrack {
    /// What it sounds like.
    pub tags: TrackTags,
    /// How loud it feels, in LUFS.
    pub volume: f32,
    /// Where the most intense part is, in seconds, if one stands out.
    pub peak: Option<f64>,
}

/// A music file that the app cannot use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FailedFile {
    /// The path.
    pub path: PathBuf,
    /// The reason.
    pub problem: FileProblem,
}

/// How much music this device has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct MusicCount {
    /// The tracks that can play.
    pub tracks: u32,
    /// Those that the analysis heard.
    pub heard: u32,
    /// The files that the app cannot use.
    pub failed: u32,
}

impl Library {
    /// The tracks that can play, the oldest first.
    ///
    /// # Errors
    ///
    /// The database fails or holds a wrong value.
    pub async fn local_tracks(&self) -> Result<Vec<LocalTrack>, LibraryError> {
        let last: Option<i64> = sqlx::query_scalar("SELECT max(rowid) FROM tracks")
            .fetch_one(&self.pool)
            .await?;
        let mut others = self.other_ids().await?.by_track();
        let mut tracks: Vec<LocalTrack> = Vec::new();
        let mut start = 0;
        while start < last.unwrap_or(0) {
            let rows = sqlx::query(
                "SELECT tracks.*, file.id AS file, file.path, folder.path AS root,
                 heard.volume, heard.signal, heard.vector,
                 heard.seconds AS heard_seconds
                 FROM tracks
                 JOIN music_files AS file
                 ON file.track = tracks.id AND file.missing = 0 AND file.problem IS NULL
                 JOIN music_folders AS folder ON folder.id = file.folder
                 LEFT JOIN track_analyses AS heard
                 ON heard.sound = file.sound AND heard.method = ?
                 WHERE tracks.rowid > ? AND tracks.rowid <= ?
                 ORDER BY tracks.rowid, heard.sound IS NULL, file.id",
            )
            .bind(METHOD)
            .bind(start)
            .bind(start + PAGE)
            .fetch_all(&self.pool)
            .await?;
            for row in &rows {
                let id: String = row.try_get("id")?;
                match tracks.last_mut() {
                    Some(track) if track.id.as_str() == id => {
                        track.files.push(row.try_get("file")?);
                    }
                    _ => tracks.push(local_track(row, id)?),
                }
            }
            start += PAGE;
        }
        for track in &mut tracks {
            track.others = others.remove(&track.id).unwrap_or_default();
        }
        Ok(tracks)
    }

    /// Counts the music.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn music_count(&self) -> Result<MusicCount, LibraryError> {
        let row = sqlx::query(
            "SELECT count(DISTINCT track) FILTER (WHERE problem IS NULL) AS tracks,
             count(DISTINCT track) FILTER (WHERE problem IS NULL AND EXISTS (
                 SELECT 1 FROM track_analyses
                 WHERE sound = music_files.sound AND method = ?)) AS heard,
             count(*) FILTER (WHERE problem IS NOT NULL) AS failed
             FROM music_files WHERE missing = 0",
        )
        .bind(METHOD)
        .fetch_one(&self.pool)
        .await?;
        Ok(MusicCount {
            tracks: row.try_get("tracks")?,
            heard: row.try_get("heard")?,
            failed: row.try_get("failed")?,
        })
    }

    /// The files that the app cannot use, by path.
    ///
    /// # Errors
    ///
    /// The database fails or holds a wrong value.
    pub async fn failed_music(&self) -> Result<Vec<FailedFile>, LibraryError> {
        let rows = sqlx::query(
            "SELECT folder.path AS root, file.path, file.problem
             FROM music_files AS file JOIN music_folders AS folder ON folder.id = file.folder
             WHERE file.problem IS NOT NULL AND file.missing = 0
             ORDER BY folder.path, file.path",
        )
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|row| {
                Ok(FailedFile {
                    path: whole_path(row)?,
                    problem: problem_from(row.try_get("problem")?)?
                        .ok_or(LibraryError::Value("problem"))?,
                })
            })
            .collect()
    }

    /// The place of a music file, if it is not missing.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn music_file(&self, file: i64) -> Result<Option<PathBuf>, LibraryError> {
        let row = sqlx::query(
            "SELECT folder.path AS root, file.path
             FROM music_files AS file JOIN music_folders AS folder ON folder.id = file.folder
             WHERE file.id = ? AND file.missing = 0",
        )
        .bind(file)
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref().map(whole_path).transpose()
    }
}

/// The path of a file, from the columns `root` and `path`.
pub(super) fn whole_path(row: &SqliteRow) -> Result<PathBuf, LibraryError> {
    let (root, path): (String, String) = (row.try_get("root")?, row.try_get("path")?);
    Ok(path_in(Path::new(&root), &path))
}

fn local_track(row: &SqliteRow, id: String) -> Result<LocalTrack, LibraryError> {
    let words = words_around(row)?;
    let heard = match (
        json_column(row, "signal")?,
        row.try_get::<Option<Vec<u8>>, _>("vector")?,
        row.try_get("heard_seconds")?,
        row.try_get("volume")?,
    ) {
        (Some(signal), Some(vector), Some(seconds), Some(volume)) => {
            SoundVector::from_bytes(&vector).map(|vector| TrackAnalysis {
                seconds,
                volume,
                signal,
                vector,
            })
        }
        _ => None,
    };
    Ok(LocalTrack {
        id: TrackId::try_from(id).map_err(|_| LibraryError::Value("track"))?,
        others: Vec::new(),
        title: row.try_get("title")?,
        artist: row.try_get("artist")?,
        album: row.try_get("album")?,
        number: row.try_get("number")?,
        recording: row.try_get("recording")?,
        seconds: match &heard {
            Some(heard) => Some(heard.seconds),
            None => row.try_get("seconds")?,
        },
        files: vec![row.try_get("file")?],
        heard: heard.map(|heard| HeardTrack {
            tags: heard.describe(words.vocals),
            volume: heard.volume,
            peak: heard
                .signal
                .clear_peak()
                .map(|peak| f64::from(peak) * heard.seconds),
        }),
        words,
    })
}

/// Reads the texts of a track and the names of its folders.
pub(super) fn words_around(row: &SqliteRow) -> Result<Guess, LibraryError> {
    let title: String = row.try_get("title")?;
    let (album, genre): (Option<String>, Option<String>) =
        (row.try_get("album")?, row.try_get("genre")?);
    let (root, path): (String, String) = (row.try_get("root")?, row.try_get("path")?);
    let mut folders = path.rsplit('/');
    let name = folders.next().unwrap_or_default();
    let root = Path::new(&root)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    let around = std::iter::once(name)
        .chain(album.as_deref())
        .chain(genre.as_deref())
        .chain(folders)
        .chain(std::iter::once(root));
    let mut words = guess(&title, around);
    // Only a song brings its own words. A drama can have them too, and it stays a drama.
    if row.try_get("lyrics")? && words.vocals != Some(Vocals::Speech) {
        words.vocals = Some(Vocals::Lyrics);
    }
    Ok(words)
}
