use std::sync::Arc;

use readsonance_music::Labels;
use readsonance_music::folder::{FileProblem, path_in, walk};
use readsonance_music::sound::{Fingerprinting, SoundError, SoundFile, SoundId};
use serde::Serialize;
use sqlx::{Row, SqliteConnection};

use crate::error::LibraryError;
use crate::music::MusicFolder;
use crate::music::identity::{About, Before, remove_empty_tracks, track_of};
use crate::music::plan::{KnownFile, Plan, ToOpen, compare};
use crate::store::Library;

/// How many files one write stores. A restart loses at most one group.
const GROUP: usize = 100;

/// How far a scan is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct ScanProgress {
    /// The new and changed files that the scan opened.
    pub done: usize,
    /// All the new and changed files.
    pub total: usize,
}

/// The result of a scan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scan {
    /// Whether something is different from the last scan.
    pub changed: bool,
    /// Whether it read all the folders. A change of the folders stops a scan.
    pub complete: bool,
}

/// An opened file.
struct Opened {
    file: ToOpen,
    result: Result<(Labels, Option<f64>, Option<SoundId>), FileProblem>,
}

impl Library {
    /// Looks for new, changed, moved and missing files in the folders with music. It never changes
    /// a file.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn scan_music(
        &self,
        progress: impl Fn(ScanProgress) + Send,
    ) -> Result<Scan, LibraryError> {
        let (_scanning, version) = self.music.scan().await;
        let folders = Arc::new(self.music_folders().await?);
        let known = self.known_files().await?;
        let to_walk = Arc::clone(&folders);
        let mut plan = tokio::task::spawn_blocking(move || {
            let walks = to_walk
                .iter()
                .map(|folder| (folder.id, walk(&folder.path)))
                .collect();
            compare(known, walks)
        })
        .await?;
        let open = std::mem::take(&mut plan.open);
        let mut scan = Scan {
            changed: plan != Plan::default(),
            complete: true,
        };
        self.store_places(&plan).await?;
        let mut state = ScanProgress {
            done: 0,
            total: open.len(),
        };
        let mut rest = open.into_iter().peekable();
        while rest.peek().is_some() {
            if !self.music.is_current(version) {
                scan.complete = false;
                break;
            }
            progress(state);
            let group: Vec<ToOpen> = rest.by_ref().take(GROUP).collect();
            state.done += group.len();
            let folders = Arc::clone(&folders);
            let opened = tokio::task::spawn_blocking(move || {
                group
                    .into_iter()
                    .map(|file| open_file(&folders, file))
                    .collect::<Vec<_>>()
            })
            .await?;
            let mut change = self.pool.begin_with("BEGIN IMMEDIATE").await?;
            for file in opened {
                scan.changed |= store_file(&mut change, file).await?;
            }
            change.commit().await?;
        }
        if scan.changed {
            let mut change = self.pool.begin_with("BEGIN IMMEDIATE").await?;
            remove_empty_tracks(&mut change).await?;
            change.commit().await?;
        }
        progress(state);
        Ok(scan)
    }

    async fn known_files(&self) -> Result<Vec<KnownFile>, LibraryError> {
        let rows = sqlx::query(
            "SELECT id, folder, path, bytes, modified, missing, problem FROM music_files",
        )
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|row| {
                Ok(KnownFile {
                    id: row.try_get("id")?,
                    folder: row.try_get("folder")?,
                    path: row.try_get("path")?,
                    bytes: row.try_get::<i64, _>("bytes")?.cast_unsigned(),
                    modified: row.try_get("modified")?,
                    missing: row.try_get("missing")?,
                    problem: problem_from(row.try_get("problem")?)?,
                })
            })
            .collect()
    }

    /// Stores what does not need an open file.
    async fn store_places(&self, plan: &Plan) -> Result<(), LibraryError> {
        let mut change = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        for file in &plan.moved {
            sqlx::query("UPDATE music_files SET folder = ?, path = ?, missing = 0 WHERE id = ?")
                .bind(file.folder)
                .bind(&file.path)
                .bind(file.id)
                .execute(&mut *change)
                .await?;
        }
        for (files, missing) in [(&plan.back, false), (&plan.gone, true)] {
            for file in files {
                sqlx::query("UPDATE music_files SET missing = ? WHERE id = ?")
                    .bind(missing)
                    .bind(file)
                    .execute(&mut *change)
                    .await?;
            }
        }
        change.commit().await?;
        Ok(())
    }
}

fn open_file(folders: &[MusicFolder], file: ToOpen) -> Opened {
    let result = match (
        file.file.problem,
        folders.iter().find(|one| one.id == file.folder),
    ) {
        (Some(problem), _) => Err(problem),
        (None, None) => Err(FileProblem::Unreadable),
        (None, Some(folder)) => read_file(folder, &file).map_err(|error| (&error).into()),
    };
    Opened { file, result }
}

fn read_file(
    folder: &MusicFolder,
    file: &ToOpen,
) -> Result<(Labels, Option<f64>, Option<SoundId>), SoundError> {
    let path = path_in(&folder.path, &file.file.path);
    let mut sound = SoundFile::open(&path)?;
    let (labels, seconds) = (sound.labels(), sound.seconds());
    // Only the sound can say whether a changed file is still the same track. The sound of a new
    // file can wait for its analysis.
    if file.known.is_none() {
        return Ok((labels, seconds, None));
    }
    let mut reading = Fingerprinting::open(&path)?;
    loop {
        if let Some(found) = reading.step()? {
            return Ok((labels, seconds.or(found.seconds), Some(found.sound)));
        }
    }
}

/// Stores an opened file, and says whether something is different.
async fn store_file(
    connection: &mut SqliteConnection,
    opened: Opened,
) -> Result<bool, LibraryError> {
    let Opened { file, result } = opened;
    let found = &file.file;
    let row = match file.known {
        Some(id) => {
            sqlx::query("SELECT track, sound, missing, problem FROM music_files WHERE id = ?")
                .bind(id)
                .fetch_optional(&mut *connection)
                .await?
        }
        None => None,
    };
    let (mut track, mut sound) = match &row {
        Some(row) => (
            row.try_get::<Option<String>, _>("track")?,
            row.try_get::<Option<String>, _>("sound")?,
        ),
        None => (None, None),
    };
    // A file with a problem keeps its track, because a file in the middle of a copy looks damaged.
    let problem = match result {
        Err(problem) => Some(problem),
        Ok((labels, seconds, new_sound)) => {
            let about = About {
                labels,
                seconds,
                path: found.path.clone(),
            };
            let before = track.map(|track| Before {
                track,
                sound: sound.take(),
            });
            track = Some(track_of(connection, &about, new_sound.as_ref(), before.as_ref()).await?);
            sound = new_sound.map(String::from);
            None
        }
    };
    // Each scan tries a file that the system does not let the app read.
    let is_same = match (&row, problem) {
        (Some(row), Some(problem)) => {
            !row.try_get::<bool, _>("missing")?
                && problem_from(row.try_get("problem")?)? == Some(problem)
        }
        _ => false,
    };
    sqlx::query(
        "INSERT INTO music_files (folder, path, bytes, modified, problem, track, sound)
         VALUES (?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (folder, path) DO UPDATE SET bytes = excluded.bytes,
         modified = excluded.modified, missing = 0, problem = excluded.problem,
         track = excluded.track, sound = excluded.sound",
    )
    .bind(file.folder)
    .bind(&found.path)
    .bind(found.bytes.cast_signed())
    .bind(found.modified)
    .bind(problem.map(problem_name).transpose()?)
    .bind(track)
    .bind(sound)
    .execute(connection)
    .await?;
    Ok(!is_same)
}

/// The name of a problem in the database.
pub(super) fn problem_name(problem: FileProblem) -> Result<String, LibraryError> {
    match serde_json::to_value(problem)? {
        serde_json::Value::String(name) => Ok(name),
        _ => Err(LibraryError::Value("problem")),
    }
}

pub(super) fn problem_from(name: Option<String>) -> Result<Option<FileProblem>, LibraryError> {
    name.map(|name| {
        serde_json::from_value(serde_json::Value::String(name))
            .map_err(|_| LibraryError::Value("problem"))
    })
    .transpose()
}
