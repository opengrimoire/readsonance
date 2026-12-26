//! The videos of YouTube that the person adds, from the browser or with a link.

use std::sync::Arc;

use readsonance_browser::Addition;
use readsonance_library::{Library, OwnVideo, Twin};
use readsonance_music::catalog::{Name, TrackId, VideoId};
use readsonance_music::vocabulary::Vocals;
use readsonance_playback::{Pool, PoolTrack, Session, Twins};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};
use tokio::sync::mpsc;

use crate::error::{AppError, ErrorCode};
use crate::state::App;

/// The event that says that the person added a new video in the browser.
const VIDEO_ADDED: &str = "video-added";

/// A track of any source, by its names.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct NamedTrack {
    id: TrackId,
    title: String,
    artist: Option<String>,
    album: Option<String>,
}

impl From<&PoolTrack> for NamedTrack {
    fn from(track: &PoolTrack) -> Self {
        Self {
            id: track.track.id.clone(),
            title: track.title.clone(),
            artist: track.artist.clone(),
            album: track.album.clone(),
        }
    }
}

/// A video in the list.
#[derive(Debug, Serialize)]
pub struct VideoEntry {
    video: VideoId,
    /// The track that has its tags. It is the twin, when there is one.
    track: TrackId,
    title: Name,
    vocals: Option<Vocals>,
    needs_tags: bool,
    blocked: bool,
    /// The track with the same recording, when the person said so.
    twin: Option<NamedTrack>,
    /// A track that is probably the same. The person did not answer yet.
    offer: Option<NamedTrack>,
}

/// A video that the person wrote.
#[derive(Clone, Debug, Deserialize)]
pub struct NewVideo {
    video: VideoId,
    title: String,
}

/// Joins the videos with what the pool knows about them.
fn entries(videos: Vec<OwnVideo>, pool: &Pool) -> Vec<VideoEntry> {
    let twins = Twins::new(pool);
    videos
        .into_iter()
        .map(|own| {
            // A video that is new can wait a moment for its place in the pool.
            let track = pool.track(&own.id);
            let twin = match &own.twin {
                Twin::Track(id) => pool.track(id).map(NamedTrack::from),
                Twin::Unknown | Twin::Nobody => None,
            };
            let is_alone = track.is_none_or(PoolTrack::is_only_video);
            let offer = (own.twin == Twin::Unknown && is_alone)
                .then(|| twins.of(own.title.as_str()))
                .flatten();
            VideoEntry {
                track: track.map_or(own.id, |track| track.track.id.clone()),
                video: own.video,
                title: own.title,
                vocals: track.and_then(|track| track.track.vocals),
                needs_tags: track.is_none_or(PoolTrack::needs_tags),
                blocked: track.is_some_and(|track| track.said.blocked),
                twin,
                offer: offer.map(NamedTrack::from),
            }
        })
        .collect()
}

/// Stores the videos that the person adds in the browser, and tells the window about the new ones.
pub fn follow(
    window: AppHandle,
    library: Library,
    session: Session,
    mut additions: mpsc::UnboundedReceiver<Addition>,
) {
    tauri::async_runtime::spawn(async move {
        while let Some(addition) = additions.recv().await {
            // Without an answer, the extension tells the person that it failed.
            let is_new = match store(&library, &addition).await {
                Ok(is_new) => is_new,
                Err(error) => {
                    eprintln!("A video of the browser cannot be stored: {error}");
                    continue;
                }
            };
            addition.stored(is_new);
            if !is_new {
                continue;
            }
            session.music_changed();
            if let Err(error) = window.emit(VIDEO_ADDED, ()) {
                eprintln!("The window did not get an event: {error}");
            }
        }
    });
}

async fn store(
    library: &Library,
    addition: &Addition,
) -> Result<bool, Box<dyn std::error::Error + Send + Sync>> {
    let video = VideoId::try_from(addition.video.as_str().to_owned())?;
    // A page can have a title without any letter.
    let title = match Name::cleaned(&addition.title) {
        Some(title) => title,
        None => Name::try_from(video.as_str().to_owned())?,
    };
    Ok(library.add_video(&video, &title).await?)
}

/// Reads a name that a person wrote. It can have marks that came with a copied text.
fn named(title: &str) -> Result<Name, AppError> {
    Name::cleaned(title).ok_or_else(|| AppError::new(ErrorCode::Request, "a video needs a name"))
}

/// The videos of the person, the newest first.
#[tauri::command]
pub async fn list_videos(app: State<'_, App>) -> Result<Vec<VideoEntry>, AppError> {
    let videos = app.library.videos().await?;
    let pool = Arc::clone(&app.music.session.pool().borrow());
    Ok(entries(videos, &pool))
}

/// Adds the videos of some links. The first one ends at the top of the list.
#[tauri::command]
pub async fn add_videos(app: State<'_, App>, videos: Vec<NewVideo>) -> Result<(), AppError> {
    let videos = videos
        .into_iter()
        .map(|NewVideo { video, title }| Ok((video, named(&title)?)))
        .collect::<Result<Vec<_>, AppError>>()?;
    let mut result = Ok(());
    for (video, title) in videos.iter().rev() {
        result = app.library.add_video(video, title).await.map(|_| ());
        if result.is_err() {
            break;
        }
    }
    // The ones before an error stay.
    app.music.session.music_changed();
    Ok(result?)
}

/// Changes the name of a video.
#[tauri::command]
pub async fn rename_video(
    app: State<'_, App>,
    video: VideoId,
    title: String,
) -> Result<(), AppError> {
    app.library.rename_video(&video, &named(&title)?).await?;
    app.music.session.music_changed();
    Ok(())
}

/// Forgets a video.
#[tauri::command]
pub async fn remove_video(app: State<'_, App>, video: VideoId) -> Result<(), AppError> {
    app.library.remove_video(&video).await?;
    app.music.session.music_changed();
    Ok(())
}

/// Says which track has the same recording as a video, or that there is none.
#[tauri::command]
pub async fn set_twin(
    app: State<'_, App>,
    video: VideoId,
    twin: Option<TrackId>,
) -> Result<(), AppError> {
    app.library.set_twin(&video, twin.as_ref()).await?;
    app.music.session.music_changed();
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test stops at the first surprise")]

    use std::collections::BTreeMap;

    use readsonance_library::LocalTrack;
    use readsonance_music::Guess;

    use super::*;

    fn own(video: &str, title: &str, twin: Twin) -> OwnVideo {
        let video = VideoId::try_from(video.to_owned()).unwrap();
        OwnVideo {
            id: TrackId::of_video(&video),
            video,
            title: title.to_owned().try_into().unwrap(),
            twin,
        }
    }

    fn file(id: &str, title: &str) -> LocalTrack {
        LocalTrack {
            id: id.to_owned().try_into().unwrap(),
            others: Vec::new(),
            title: title.to_owned(),
            artist: Some("Ana Ruiz".to_owned()),
            album: None,
            number: None,
            recording: None,
            seconds: None,
            files: vec![],
            words: Guess::default(),
            heard: None,
        }
    }

    #[test]
    fn a_video_gets_an_offer_until_the_person_answers() {
        let id: TrackId = "000000000001".to_owned().try_into().unwrap();
        let videos = vec![
            own("AAAAAAAAAAA", "Ana Ruiz - Quiet Town", Twin::Unknown),
            own("BBBBBBBBBBB", "Ana Ruiz - Quiet Town", Twin::Nobody),
            own(
                "CCCCCCCCCCC",
                "Ana Ruiz - Quiet Town",
                Twin::Track(id.clone()),
            ),
        ];
        let local = vec![file(id.as_str(), "Quiet Town")];
        let pool = Pool::new(&[], local, videos.clone(), &BTreeMap::new());
        let entries = entries(videos, &pool);
        let answers: Vec<_> = entries
            .iter()
            .map(|entry| (entry.offer.is_some(), entry.twin.is_some()))
            .collect();
        assert_eq!(answers, [(true, false), (false, false), (false, true)]);
        assert_eq!(entries.last().map(|entry| &entry.track), Some(&id));
        assert!(entries.iter().all(|entry| entry.needs_tags));
    }

    #[test]
    fn a_new_video_is_in_the_list_before_the_player_knows_it() {
        let videos = vec![own("AAAAAAAAAAA", "The sea", Twin::Unknown)];
        let entries = entries(videos.clone(), &Pool::default());
        let tracks: Vec<_> = entries.iter().map(|entry| &entry.track).collect();
        assert_eq!(tracks, [&videos[0].id]);
        assert!(entries.iter().all(|entry| entry.needs_tags));
    }
}
