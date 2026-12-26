//! Commands about the books of the library.
//!
//! The interface knows a book by its ID. It never sends or receives a path of the disk.

use std::path::{Path, PathBuf};

use readsonance_library::{Added, BookElsewhere, BookId, Library, LibraryError};
use serde::Serialize;
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::{DialogExt, FilePath};
use tokio::sync::oneshot;

use crate::error::{AppError, ErrorCode};
use crate::state::App;

/// The event with the result of adding files.
pub const BOOKS_ADDED: &str = "books-added";
/// The event that says that a second start of the app brought a book.
#[cfg(desktop)]
pub const BOOK_OPENED: &str = "book-opened";
/// The event that says whether files are over the window.
pub const FILES_OVER: &str = "files-over";

/// A book in the list.
#[derive(Debug, Serialize)]
pub struct BookView {
    id: String,
    title: Option<String>,
    authors: Vec<String>,
    language: Option<String>,
    progress: Option<f32>,
    cover: bool,
}

/// What happened with one file.
#[derive(Clone, Debug, Serialize)]
pub struct AddedFile {
    /// The name of the file, without its folder.
    name: String,
    book: Option<String>,
    /// Whether the library did not have the book.
    new: bool,
    error: Option<AppError>,
}

impl AddedFile {
    fn new(name: String, result: Result<Added, LibraryError>) -> Self {
        match result {
            Ok(added) => Self {
                name,
                book: Some(added.book.to_string()),
                new: added.new,
                error: None,
            },
            Err(error) => Self::failed(name, error.into()),
        }
    }

    const fn failed(name: String, error: AppError) -> Self {
        Self {
            name,
            book: None,
            new: false,
            error: Some(error),
        }
    }
}

/// Reads an ID that comes from the interface.
pub fn book_id(text: String) -> Result<BookId, AppError> {
    BookId::try_from(text).map_err(|_| AppError::new(ErrorCode::Request, "the ID is not valid"))
}

/// The books of the library.
#[tauri::command]
pub async fn list_books(app: State<'_, App>) -> Result<Vec<BookView>, AppError> {
    let books = app.library.books().await?;
    Ok(books
        .into_iter()
        .map(|book| BookView {
            id: book.id.to_string(),
            title: book.title,
            authors: book.authors,
            language: book.language,
            progress: book.progress,
            cover: book.cover,
        })
        .collect())
}

/// The books that are only on another device.
#[tauri::command]
pub async fn books_elsewhere(app: State<'_, App>) -> Result<Vec<BookElsewhere>, AppError> {
    Ok(app.library.books_elsewhere().await?)
}

/// Lets the person choose files and adds them. The result is empty when they choose nothing.
#[tauri::command]
pub async fn choose_books(
    handle: AppHandle,
    app: State<'_, App>,
) -> Result<Vec<AddedFile>, AppError> {
    let (send, receive) = oneshot::channel();
    handle
        .dialog()
        .file()
        .add_filter("EPUB", &["epub"])
        .pick_files(move |files| {
            // The receiver only goes away when the app closes.
            let _ = send.send(files);
        });
    let files = receive
        .await
        .map_err(|error| AppError::new(ErrorCode::Internal, error))?
        .unwrap_or_default();
    let mut results = Vec::with_capacity(files.len());
    for file in files {
        results.push(add_chosen(&handle, &app.library, file).await);
    }
    Ok(results)
}

/// Adds a file from the window of the system.
#[cfg(desktop)]
async fn add_chosen(_handle: &AppHandle, library: &Library, file: FilePath) -> AddedFile {
    match file.into_path() {
        Ok(path) => add_file(library, &path).await,
        Err(error) => AddedFile::failed(String::new(), AppError::new(ErrorCode::File, error)),
    }
}

/// Adds a file from the window of the system, which gives an address and not a path.
#[cfg(mobile)]
async fn add_chosen(handle: &AppHandle, library: &Library, file: FilePath) -> AddedFile {
    let phone = crate::phone::phone(handle);
    match phone.open_document(&file.to_string()).await {
        Ok((file, name)) => {
            let name = name.unwrap_or_default();
            let added = library.add_open(file, Path::new(&name)).await;
            AddedFile::new(name, added)
        }
        Err(error) => AddedFile::failed(String::new(), error),
    }
}

/// Adds files one by one, so that a bad one does not stop the others.
async fn add_files(library: &Library, paths: &[PathBuf]) -> Vec<AddedFile> {
    let mut results = Vec::with_capacity(paths.len());
    for path in paths {
        results.push(add_file(library, path).await);
    }
    results
}

/// Adds one file and says what happened.
pub async fn add_file(library: &Library, path: &Path) -> AddedFile {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    AddedFile::new(name, library.add(path).await)
}

/// Adds the files that the person dropped on the window and tells the interface.
pub fn add_dropped(handle: &AppHandle, paths: Vec<PathBuf>) {
    let handle = handle.clone();
    tauri::async_runtime::spawn(async move {
        let results = add_files(&handle.state::<App>().library, &paths).await;
        if let Err(error) = handle.emit(BOOKS_ADDED, results) {
            eprintln!("The window did not get the new books: {error}");
        }
    });
}

/// Removes a book and its copy.
#[tauri::command]
pub async fn remove_book(app: State<'_, App>, id: String) -> Result<(), AppError> {
    Ok(app.library.remove(&book_id(id)?).await?)
}

/// The image of a cover. The library only keeps covers that are images, whatever the book says.
#[tauri::command]
pub async fn book_cover(app: State<'_, App>, id: String) -> Result<Response, AppError> {
    let cover = app.library.cover(&book_id(id)?).await?;
    Ok(Response::new(
        cover.map(|(_, image)| image).unwrap_or_default(),
    ))
}

/// Gives the book that the person opened from the system, once. The app can start with it, or get
/// it later from a second start.
#[tauri::command]
pub fn opened_with(app: State<'_, App>) -> Result<Option<AddedFile>, AppError> {
    app.take_opened()
}

/// Follows the next starts of the app: shows the window, and opens their files.
#[cfg(desktop)]
pub fn follow_starts(handle: &AppHandle, mut first: crate::single::First) {
    let handle = handle.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            let file = first.next().await;
            for window in handle.webview_windows().values() {
                // The system decides whether the window can come to the front.
                if let Err(error) = window.unminimize().and_then(|()| window.set_focus()) {
                    eprintln!("The window cannot be shown: {error}");
                }
            }
            let Some(file) = file else { continue };
            let app = handle.state::<App>();
            let added = add_file(&app.library, &file).await;
            let told = app.open_later(added).map(|()| handle.emit(BOOK_OPENED, ()));
            if !matches!(told, Ok(Ok(()))) {
                eprintln!("The window did not get the book: {told:?}");
            }
        }
    });
}
