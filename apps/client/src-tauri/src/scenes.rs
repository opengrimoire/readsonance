//! The scenes of the open book, and the music of each one.

use readsonance_book::Locator;
use readsonance_director::BookPlan;
use readsonance_playback::{SceneDetails, SceneTrack};
use readsonance_sync::Place;
use serde::Serialize;
use tauri::State;

use crate::books::book_id;
use crate::error::{AppError, ErrorCode};
use crate::reading::{MAX_QUERY_BYTES, in_background};
use crate::state::App;

/// Enough to recognize a scene, in characters.
const FIRST_WORDS: usize = 90;

/// One scene, with what only the text of the book knows.
#[derive(Debug, Serialize)]
pub struct SceneView {
    #[serde(flatten)]
    scene: SceneDetails,
    /// The middle of the scene.
    place: Locator,
    /// Its first words.
    words: String,
}

/// Every scene of the open book. Nothing, before the player knows the book.
#[tauri::command]
pub async fn book_scenes(app: State<'_, App>, id: String) -> Result<Option<BookPlan>, AppError> {
    let Some(scenes) = app.music.stage.scenes(&book_id(id)?).await else {
        return Ok(None);
    };
    in_background(&app.library, move |_| Ok(Some(scenes.all()))).await
}

/// The scene that contains a place. Nothing, when the person did not read so far.
#[tauri::command]
pub async fn scene_details(
    app: State<'_, App>,
    id: String,
    place: Locator,
) -> Result<Option<SceneView>, AppError> {
    let book = book_id(id)?;
    let is_here = !matches!(app.music.stage.view().borrow().place, Place::There { .. });
    let Some(scenes) = app.music.stage.scenes(&book).await else {
        return Ok(None);
    };
    in_background(&app.library, move |library| {
        let Some(mut scene) = scenes.details(place) else {
            return Ok(None);
        };
        if !is_here {
            // Only the device that plays knows its own tracks.
            scene.track = None;
            scene.reasons = Vec::new();
        }
        let text = library.text(&book)?;
        let (section, offset) = scene.middle;
        Ok(Some(SceneView {
            place: text.locator(section, offset).unwrap_or(scene.start),
            words: text.first_words(scene.start, scene.end, FIRST_WORDS),
            scene,
        }))
    })
    .await
}

/// The tracks that the person can choose for the scene that contains a place, the best first.
/// Without a search, it gives the first ones.
#[tauri::command]
pub async fn scene_tracks(
    app: State<'_, App>,
    id: String,
    place: Locator,
    query: String,
) -> Result<Vec<SceneTrack>, AppError> {
    if query.len() > MAX_QUERY_BYTES {
        return Err(AppError::new(ErrorCode::Request, "the search is too long"));
    }
    let Some(scenes) = app.music.stage.scenes(&book_id(id)?).await else {
        return Ok(Vec::new());
    };
    in_background(&app.library, move |_| {
        Ok(scenes.tracks(place, &query).unwrap_or_default())
    })
    .await
}
