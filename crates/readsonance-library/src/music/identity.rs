//! Decides which files are the same track.

use readsonance_music::Labels;
use readsonance_music::folder::{album_of, title_of};
use readsonance_music::sound::SoundId;
use sqlx::{Row, SqliteConnection};

use crate::changes::Kind;
use crate::error::LibraryError;

/// The most difference between two files of one recording, in seconds. Encoders add some silence.
pub(super) const SAME_LENGTH: f64 = 2.0;

/// What a file says about its track.
pub(super) struct About {
    pub labels: Labels,
    pub seconds: Option<f64>,
    /// The path of the file, for the texts that the labels do not have.
    pub path: String,
}

/// The track of a file before the file changed, and the sound that it had, if that is known.
pub(super) struct Before {
    pub track: String,
    pub sound: Option<String>,
}

/// Finds or creates the track of a file.
pub(super) async fn track_of(
    connection: &mut SqliteConnection,
    about: &About,
    sound: Option<&SoundId>,
    before: Option<&Before>,
) -> Result<String, LibraryError> {
    let identity = about.labels.identity();
    if let Some(before) = before {
        let has_same_sound = match (&before.sound, sound) {
            (Some(old), Some(new)) => old == new.as_str(),
            // Nobody heard the old file, so its place is the best hint.
            (None, _) => true,
            (Some(_), None) => false,
        };
        let has_same_texts = by_identity(
            connection,
            identity.as_deref(),
            about.seconds,
            Some(&before.track),
        )
        .await?
        .is_some();
        if has_same_sound || has_same_texts {
            write(connection, &before.track, about, identity.as_deref()).await?;
            return Ok(before.track.clone());
        }
    }
    if let Some(track) = by_sound(connection, sound).await? {
        return Ok(track);
    }
    if let Some(track) = by_identity(connection, identity.as_deref(), about.seconds, None).await? {
        return Ok(track);
    }
    let track: String = sqlx::query_scalar(
        "INSERT INTO tracks (id, title, lyrics) VALUES (lower(hex(randomblob(6))), '', 0)
         RETURNING id",
    )
    .fetch_one(&mut *connection)
    .await?;
    write(connection, &track, about, identity.as_deref()).await?;
    Ok(track)
}

async fn write(
    connection: &mut SqliteConnection,
    track: &str,
    about: &About,
    identity: Option<&str>,
) -> Result<(), LibraryError> {
    let labels = &about.labels;
    let title = labels
        .title
        .clone()
        .or_else(|| title_of(&about.path))
        .map_or_else(|| about.path.clone(), String::from);
    let album = labels.album.clone().or_else(|| album_of(&about.path));
    sqlx::query(
        "UPDATE tracks SET title = ?, artist = ?, album = ?, genre = ?, number = ?, seconds = ?,
         recording = ?, lyrics = ?, identity = ? WHERE id = ?",
    )
    .bind(title)
    .bind(labels.artist.as_ref().map(|name| name.as_str()))
    .bind(album.as_ref().map(|name| name.as_str()))
    .bind(labels.genre.as_ref().map(|name| name.as_str()))
    .bind(labels.number)
    .bind(about.seconds)
    .bind(labels.musicbrainz.as_ref().map(|id| id.as_str()))
    .bind(labels.lyrics)
    .bind(identity)
    .bind(track)
    .execute(connection)
    .await?;
    Ok(())
}

async fn by_sound(
    connection: &mut SqliteConnection,
    sound: Option<&SoundId>,
) -> Result<Option<String>, LibraryError> {
    let Some(sound) = sound else { return Ok(None) };
    let track = sqlx::query_scalar(
        "SELECT track FROM music_files WHERE sound = ? AND track IS NOT NULL ORDER BY id LIMIT 1",
    )
    .bind(sound.as_str())
    .fetch_optional(connection)
    .await?;
    Ok(track)
}

/// Finds a track with the same texts and length. `only` asks about one track.
async fn by_identity(
    connection: &mut SqliteConnection,
    identity: Option<&str>,
    seconds: Option<f64>,
    only: Option<&str>,
) -> Result<Option<String>, LibraryError> {
    let (Some(identity), Some(seconds)) = (identity, seconds) else {
        return Ok(None);
    };
    let track = sqlx::query_scalar(
        "SELECT id FROM tracks
         WHERE identity = ?1 AND abs(seconds - ?2) <= ?3 AND (?4 IS NULL OR id = ?4)
         ORDER BY rowid LIMIT 1",
    )
    .bind(identity)
    .bind(seconds)
    .bind(SAME_LENGTH)
    .bind(only)
    .fetch_optional(connection)
    .await?;
    Ok(track)
}

/// Joins the tracks of the files with this sound. The one that the person changed stays, and then
/// the oldest one.
pub(super) async fn join_by_sound(
    connection: &mut SqliteConnection,
    sound: &SoundId,
) -> Result<(), LibraryError> {
    let tracks = sqlx::query(
        "SELECT id FROM tracks
         WHERE id IN (SELECT track FROM music_files WHERE sound = ?)
         ORDER BY EXISTS (SELECT 1 FROM fields WHERE kind = ? AND record = tracks.id) DESC, rowid",
    )
    .bind(sound.as_str())
    .bind(Kind::Track.as_str())
    .fetch_all(&mut *connection)
    .await?;
    let Some((first, others)) = tracks.split_first() else {
        return Ok(());
    };
    for other in others {
        sqlx::query("UPDATE music_files SET track = ? WHERE track = ?")
            .bind(first.try_get::<String, _>("id")?)
            .bind(other.try_get::<String, _>("id")?)
            .execute(&mut *connection)
            .await?;
    }
    if !others.is_empty() {
        remove_empty_tracks(connection).await?;
    }
    Ok(())
}

/// Removes the tracks without a file, except those that the person changed.
pub(super) async fn remove_empty_tracks(
    connection: &mut SqliteConnection,
) -> Result<(), LibraryError> {
    sqlx::query(
        "DELETE FROM tracks
         WHERE NOT EXISTS (SELECT 1 FROM music_files WHERE track = tracks.id)
         AND NOT EXISTS (SELECT 1 FROM fields WHERE kind = ? AND record = tracks.id)",
    )
    .bind(Kind::Track.as_str())
    .execute(connection)
    .await?;
    Ok(())
}
