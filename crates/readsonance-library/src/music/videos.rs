//! The videos of YouTube that a person added. They travel between their devices.

use std::collections::BTreeMap;

use readsonance_music::catalog::{Name, TrackId, VideoId};
use sqlx::Row;

use crate::changes::Kind;
use crate::clock::Clock;
use crate::error::LibraryError;
use crate::store::Library;

use super::corrections::describe;

/// The most videos of one person. The list shows them all.
const MOST_VIDEOS: usize = 2_000;

/// The video, or nothing after the person removed it.
pub(super) const VIDEO: &str = "video";
/// The name that the person sees.
const TITLE: &str = "title";
/// The other track with the same recording, or nothing when the person said that there is none.
pub(super) const TWIN: &str = "twin";

/// Whether another track has the same recording as a video.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Twin {
    /// The person did not say it yet.
    #[default]
    Unknown,
    /// The person said that no track is the same.
    Nobody,
    /// This one.
    Track(TrackId),
}

/// A video that the person added.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnVideo {
    /// The ID of its track. Every device gives the same one to a video.
    pub id: TrackId,
    /// The video.
    pub video: VideoId,
    /// Its name.
    pub title: Name,
    /// The other track with the same recording.
    pub twin: Twin,
}

impl Library {
    /// Adds a video. Says whether it is new: one that is already there keeps its name.
    ///
    /// # Errors
    ///
    /// The person has too many videos, or the database fails.
    pub async fn add_video(&self, video: &VideoId, title: &Name) -> Result<bool, LibraryError> {
        let id = TrackId::of_video(video);
        let mut writer = self.writer().await?;
        let present: Vec<String> = sqlx::query_scalar(
            "SELECT record FROM fields WHERE kind = ? AND field = ? AND value <> 'null'",
        )
        .bind(Kind::Track.as_str())
        .bind(VIDEO)
        .fetch_all(writer.connection())
        .await?;
        if present.iter().any(|record| record == id.as_str()) {
            return Ok(false);
        }
        if present.len() >= MOST_VIDEOS {
            return Err(LibraryError::TooManyVideos { limit: MOST_VIDEOS });
        }
        let record = id.as_str();
        writer.set(Kind::Track, record, VIDEO, video).await?;
        writer.set(Kind::Track, record, TITLE, title).await?;
        writer.commit().await?;
        Ok(true)
    }

    /// Changes the name of a video.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn rename_video(&self, video: &VideoId, title: &Name) -> Result<(), LibraryError> {
        let id = TrackId::of_video(video);
        let mut writer = self.writer().await?;
        writer.set(Kind::Track, id.as_str(), TITLE, title).await?;
        writer.commit().await
    }

    /// Forgets a video. What the person said about it stays, in case they add it again.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn remove_video(&self, video: &VideoId) -> Result<(), LibraryError> {
        let id = TrackId::of_video(video);
        let mut writer = self.writer().await?;
        let nothing = None::<VideoId>;
        writer
            .set(Kind::Track, id.as_str(), VIDEO, &nothing)
            .await?;
        writer.commit().await
    }

    /// Says which track has the same recording as a video, or that there is none.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn set_twin(
        &self,
        video: &VideoId,
        twin: Option<&TrackId>,
    ) -> Result<(), LibraryError> {
        let id = TrackId::of_video(video);
        let mut writer = self.writer().await?;
        writer.set(Kind::Track, id.as_str(), TWIN, &twin).await?;
        if let Some(twin) = twin {
            // The other track must stay without its file, and another device must recognize it.
            describe(&mut writer, twin).await?;
        }
        writer.commit().await
    }

    /// The videos of the person, the newest first.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn videos(&self) -> Result<Vec<OwnVideo>, LibraryError> {
        let rows = sqlx::query(
            "SELECT record, field, value, clock FROM fields WHERE kind = ? AND record IN (
                 SELECT record FROM fields WHERE kind = ? AND field = ? AND value <> 'null'
             )",
        )
        .bind(Kind::Track.as_str())
        .bind(Kind::Track.as_str())
        .bind(VIDEO)
        .fetch_all(&self.pool)
        .await?;
        let others = self.other_ids().await?;
        let mut parts = BTreeMap::<String, Parts>::new();
        for row in &rows {
            let part = parts.entry(row.try_get("record")?).or_default();
            let value: &str = row.try_get("value")?;
            match row.try_get::<&str, _>("field")? {
                VIDEO => {
                    part.video = serde_json::from_str(value).ok();
                    part.added = Clock::from_sql(row.try_get("clock")?);
                }
                TITLE => part.title = serde_json::from_str(value).ok(),
                TWIN => {
                    part.twin = match serde_json::from_str(value) {
                        Ok(Some(track)) => Twin::Track(others.here(track)),
                        Ok(None) => Twin::Nobody,
                        Err(_) => Twin::Unknown,
                    }
                }
                _ => {}
            }
        }
        let mut videos: Vec<(Clock, OwnVideo)> = parts
            .into_iter()
            // Another device or version of the app can write values that make no sense here.
            .filter_map(|(record, part)| {
                let (video, title) = (part.video?, part.title?);
                let own = OwnVideo {
                    id: TrackId::of_video(&video),
                    video,
                    title,
                    twin: part.twin,
                };
                (own.id.as_str() == record).then_some((part.added, own))
            })
            .collect();
        videos.sort_by_key(|(added, _)| std::cmp::Reverse(*added));
        Ok(videos.into_iter().map(|(_, video)| video).collect())
    }
}

/// The fields of a video while they come from the database.
#[derive(Default)]
struct Parts {
    video: Option<VideoId>,
    title: Option<Name>,
    twin: Twin,
    added: Clock,
}
