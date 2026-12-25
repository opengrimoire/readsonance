//! The characters of the open book, and their themes.

use readsonance_book::Locator;
use readsonance_library::BookId;
use readsonance_playback::{BookCharacters, CharacterTrack, Input};
use readsonance_scenes::characters;
use tauri::{AppHandle, Manager, State};

use crate::books::book_id;
use crate::error::{AppError, ErrorCode};
use crate::reading::{MAX_QUERY_BYTES, in_background};
use crate::state::App;

/// Finds the characters of a book that opened, and gives them to the player. The reader does not
/// wait for it.
pub fn find_characters(handle: AppHandle, book: BookId) {
    tauri::async_runtime::spawn(async move {
        let app = handle.state::<App>();
        let id = book.clone();
        let found = in_background(&app.library, move |library| {
            Ok(characters(&library.text(&id)?))
        });
        let characters = match found.await {
            Ok(characters) => Some(characters),
            Err(error) => {
                eprintln!("The characters of the book were not found: {error:?}");
                None
            }
        };
        app.music
            .session
            .send(Input::Characters { book, characters });
    });
}

/// The characters whom the person has met. Nothing, before the player knows the book.
#[tauri::command]
pub async fn book_characters(
    app: State<'_, App>,
    id: String,
) -> Result<Option<BookCharacters>, AppError> {
    let Some(scenes) = app.music.session.scenes(&book_id(id)?).await else {
        return Ok(None);
    };
    in_background(&app.library, move |_| Ok(Some(scenes.characters()))).await
}

/// The tracks that the person can choose for the theme of a character, the best first. Without a
/// search, it gives the first ones.
#[tauri::command]
pub async fn character_tracks(
    app: State<'_, App>,
    id: String,
    place: Locator,
    query: String,
) -> Result<Vec<CharacterTrack>, AppError> {
    if query.len() > MAX_QUERY_BYTES {
        return Err(AppError::new(ErrorCode::Request, "the search is too long"));
    }
    let Some(scenes) = app.music.session.scenes(&book_id(id)?).await else {
        return Ok(Vec::new());
    };
    in_background(&app.library, move |_| {
        Ok(scenes.theme_tracks(place, &query).unwrap_or_default())
    })
    .await
}
