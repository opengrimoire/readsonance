//! Commands of an open book.

use readsonance_book::{Archive, BookError, Chapter, Format, Found, Locator};
use readsonance_library::{BookChoice, BookTheme, Library, MOST_THEME_TRACKS, SectionEntry};
use readsonance_sync::Read;
use serde::Serialize;
use tauri::ipc::Response;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;
use url::Url;

use crate::analysis::or_log;
use crate::books::book_id;
use crate::characters::find_characters;
use crate::devices::{PlaceElsewhere, elsewhere, own_place};
use crate::error::{AppError, ErrorCode};
use crate::state::{App, OpenArchive};

/// More results than this do not help a person.
const MAX_RESULTS: usize = 200;
/// A person does not type more than this in the search.
pub const MAX_QUERY_BYTES: usize = 400;

/// A file inside a book.
#[derive(Debug, Serialize)]
pub struct FileEntry {
    path: String,
    size: u64,
}

/// What the reader needs to show a book.
#[derive(Debug, Serialize)]
pub struct OpenedBook {
    sections: Vec<SectionEntry>,
    chapters: Vec<Chapter>,
    files: Vec<FileEntry>,
    /// The format of the file that the person added.
    format: Format,
    /// The last place on this device.
    place: Option<Locator>,
    /// The last place on another device, if it is further and more recent.
    elsewhere: Option<PlaceElsewhere>,
}

/// Opens a book, and closes the one before. The session is a number that only grows.
#[tauri::command]
pub async fn open_book(
    handle: AppHandle,
    app: State<'_, App>,
    id: String,
    session: u64,
) -> Result<OpenedBook, AppError> {
    let book = book_id(id)?;
    app.begin(session)?;
    let contents = app.library.contents(&book).await?;
    let place = own_place(&app.library, &book).await?;
    let elsewhere = elsewhere(&app, &book, place.as_ref()).await?;
    let mut archive = app.library.archive(&book)?;
    let files = archive
        .names()
        .into_iter()
        .map(|path| FileEntry {
            size: archive.declared_size(&path).unwrap_or_default(),
            path,
        })
        .collect();
    let open = OpenArchive {
        book: book.clone(),
        archive,
    };
    let lengths = contents.sections.iter().map(|section| section.length);
    let opened = Read::Opened {
        book: book.clone(),
        sections: lengths.collect(),
    };
    app.finish(session, open, || {
        app.music.stage.read(opened);
        or_log(app.analysis.open(book.clone(), place));
    })?;
    // The interface asks for the scenes at once.
    app.music.stage.settle().await;
    find_characters(handle, book);
    Ok(OpenedBook {
        sections: contents.sections,
        chapters: contents.chapters,
        files,
        format: contents.format,
        place,
        elsewhere,
    })
}

/// Closes the book of a session. Nothing happens when a newer one is open.
#[tauri::command(async)]
pub fn close_book(app: State<'_, App>, session: u64) -> Result<(), AppError> {
    app.close(session, || {
        app.music.stage.read(Read::Closed);
        or_log(app.analysis.close());
    })
}

/// A text file of the open book, or nothing when the book does not have it.
#[tauri::command(async)]
pub fn read_text(
    app: State<'_, App>,
    id: String,
    path: String,
) -> Result<Option<String>, AppError> {
    optional(app.with_open(&book_id(id)?, |archive| archive.read_text(&path))?)
}

/// Any file of the open book. The answer is empty when the book does not have it.
#[tauri::command(async)]
pub fn read_file(app: State<'_, App>, id: String, path: String) -> Result<Response, AppError> {
    let bytes = optional(app.with_open(&book_id(id)?, |archive| archive.read(&path))?)?;
    Ok(Response::new(bytes.unwrap_or_default()))
}

/// The file that a book came from, before its conversion.
#[tauri::command]
pub async fn original_file(app: State<'_, App>, id: String) -> Result<Response, AppError> {
    Ok(Response::new(app.library.original_of(&book_id(id)?).await?))
}

/// Stores where the person is. `end` is the offset after the last text on the screen, in the same
/// section.
#[tauri::command]
pub async fn save_place(
    app: State<'_, App>,
    id: String,
    place: Locator,
    end: u32,
) -> Result<(), AppError> {
    let book = book_id(id)?;
    app.music.stage.read(Read::Shown {
        book: book.clone(),
        start: place,
        end: Locator {
            offset: end.max(place.offset),
            ..place
        },
    });
    app.library.save_position(&book, &place).await?;
    or_log(app.analysis.moved(book, place));
    Ok(())
}

/// Changes what the person wants to hear in a book.
#[tauri::command]
pub async fn choose_for_book(
    app: State<'_, App>,
    id: String,
    choice: BookChoice,
) -> Result<(), AppError> {
    let book = book_id(id)?;
    if has_long_theme(&choice) {
        return Err(AppError::new(ErrorCode::Request, "the theme is too long"));
    }
    app.library.choose_for_book(&book, &choice).await?;
    app.music.stage.choose(book).await;
    Ok(())
}

fn has_long_theme(choice: &BookChoice) -> bool {
    matches!(
        choice,
        BookChoice::Theme { theme: BookTheme::Tracks(tracks), .. } if tracks.len() > MOST_THEME_TRACKS
    )
}

/// Finds a place in the whole book, when the text of its section changed.
#[tauri::command]
pub async fn resolve_place(
    app: State<'_, App>,
    id: String,
    place: Locator,
) -> Result<Option<Locator>, AppError> {
    let book = book_id(id)?;
    in_background(&app.library, move |library| {
        Ok(library.text(&book)?.resolve(place))
    })
    .await
}

/// Finds a text in the whole book.
#[tauri::command]
pub async fn search_book(
    app: State<'_, App>,
    id: String,
    query: String,
) -> Result<Vec<Found>, AppError> {
    let book = book_id(id)?;
    if query.len() > MAX_QUERY_BYTES {
        return Err(AppError::new(ErrorCode::Request, "the search is too long"));
    }
    in_background(&app.library, move |library| {
        Ok(library.text(&book)?.search(&query, MAX_RESULTS))
    })
    .await
}

/// Opens a link of a book in the browser of the person.
#[tauri::command(async)]
pub fn open_link(handle: AppHandle, address: String) -> Result<(), AppError> {
    let url = web_address(&address)?;
    handle
        .opener()
        .open_url(url.as_str(), None::<&str>)
        .map_err(|error| AppError::new(ErrorCode::Internal, error))
}

/// Accepts only addresses of the web, because other schemes can start programs.
fn web_address(address: &str) -> Result<Url, AppError> {
    let url = Url::parse(address).map_err(|error| AppError::new(ErrorCode::Request, error))?;
    if matches!(url.scheme(), "http" | "https") {
        Ok(url)
    } else {
        Err(AppError::new(ErrorCode::Request, "not a web address"))
    }
}

/// A book often names files that it does not have. That is not an error for the reader.
fn optional<T>(result: Result<T, BookError>) -> Result<Option<T>, AppError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(BookError::Missing(_)) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// Does slow work outside the threads of the window.
pub async fn in_background<T: Send + 'static>(
    library: &Library,
    work: impl FnOnce(&Library) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    let library = library.clone();
    tauri::async_runtime::spawn_blocking(move || work(&library)).await?
}

/// The archive of an open book.
pub type BookArchive = Archive<std::io::BufReader<std::fs::File>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_addresses_open_outside() {
        assert!(web_address("https://example.com/a?b=c").is_ok());
        for address in ["file:///etc/passwd", "javascript:alert(1)", "no address"] {
            assert!(web_address(address).is_err(), "{address}");
        }
    }

    #[test]
    fn a_missing_file_is_not_an_error() {
        assert!(matches!(
            optional::<()>(Err(BookError::Missing("a".into()))),
            Ok(None)
        ));
        assert!(optional::<()>(Err(BookError::Drm)).is_err());
    }
}
