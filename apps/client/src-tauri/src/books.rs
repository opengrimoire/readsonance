//! Commands about the books of the library.
//!
//! The interface knows a book by its ID. It never sends or receives a path of the disk.

use std::path::{Path, PathBuf};

use readsonance_library::{
    Added, BookElsewhere, BookId, Library, LibraryError, Original, Stored, Warning,
};
use serde::Serialize;
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::{DialogExt, FilePath};
use tokio::sync::oneshot;

use crate::error::{AppError, ErrorCode};
use crate::state::App;

/// The event with the result of adding files.
pub const BOOKS_ADDED: &str = "books-added";
/// The event that says that the system brought a book after the start.
pub const BOOK_OPENED: &str = "book-opened";
/// The event that says whether files are over the window.
pub const FILES_OVER: &str = "files-over";

/// The names of the files that the app can open.
const FILE_ENDS: [&str; 9] = [
    "epub", "pdf", "mobi", "azw3", "azw", "prc", "fb2", "fbz", "zip",
];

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
    /// What the conversion of the file could not keep.
    warnings: Vec<Warning>,
    error: Option<AppError>,
}

impl AddedFile {
    fn new(name: String, result: Result<(Added, Vec<Warning>), AppError>) -> Self {
        match result {
            Ok((added, warnings)) => Self {
                name,
                book: Some(added.book.to_string()),
                new: added.new,
                warnings,
                error: None,
            },
            Err(error) => Self::failed(name, error),
        }
    }

    /// A file that did not become a book.
    pub const fn failed(name: String, error: AppError) -> Self {
        Self {
            name,
            book: None,
            new: false,
            warnings: Vec::new(),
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
        .add_filter("EPUB, PDF, MOBI, FB2", &FILE_ENDS)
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
        results.push(add_chosen(&handle, &app, file).await);
    }
    Ok(results)
}

/// Adds a file from the window of the system.
#[cfg(desktop)]
async fn add_chosen(handle: &AppHandle, app: &App, file: FilePath) -> AddedFile {
    match file.into_path() {
        Ok(path) => add_file(handle, app, &path).await,
        Err(error) => AddedFile::failed(String::new(), AppError::new(ErrorCode::File, error)),
    }
}

/// Adds a file from the window of the system, which gives an address and not a path.
#[cfg(mobile)]
async fn add_chosen(handle: &AppHandle, app: &App, file: FilePath) -> AddedFile {
    let phone = crate::phone::phone(handle);
    match phone.open_document(&file.to_string()).await {
        Ok((file, name)) => {
            let name = name.unwrap_or_default();
            let stored = app.library.add_open(file, Path::new(&name)).await;
            finish(handle, app, name, stored).await
        }
        Err(error) => AddedFile::failed(String::new(), error),
    }
}

/// Adds files one by one, so that a bad one does not stop the others.
async fn add_files(handle: &AppHandle, app: &App, paths: &[PathBuf]) -> Vec<AddedFile> {
    let mut results = Vec::with_capacity(paths.len());
    for path in paths {
        results.push(add_file(handle, app, path).await);
    }
    results
}

/// Adds one file and says what happened. A file of another format waits for its conversion.
async fn add_file(handle: &AppHandle, app: &App, path: &Path) -> AddedFile {
    let stored = app.library.add(path).await;
    finish(handle, app, file_name(path), stored).await
}

async fn finish(
    handle: &AppHandle,
    app: &App,
    name: String,
    stored: Result<Stored, LibraryError>,
) -> AddedFile {
    let result = match stored {
        Ok(Stored::Added(added)) => Ok((added, Vec::new())),
        Ok(Stored::Original(original)) => {
            let converter = &app.converter;
            converter
                .convert(handle, &app.library, &name, original)
                .await
        }
        Err(error) => Err(error.into()),
    };
    AddedFile::new(name, result)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The file that the app starts with.
pub enum Given {
    /// It is in the library, or it is not a book.
    Added(AddedFile),
    /// It needs a conversion, which needs the window.
    Waiting(String, Original),
}

/// Adds the file that the app starts with.
pub async fn start_with(library: &Library, path: &Path) -> Given {
    let name = file_name(path);
    match library.add(path).await {
        Ok(Stored::Original(original)) => Given::Waiting(name, original),
        Ok(Stored::Added(added)) => Given::Added(AddedFile::new(name, Ok((added, Vec::new())))),
        Err(error) => Given::Added(AddedFile::failed(name, error.into())),
    }
}

/// Converts the file that the app started with, and opens it.
pub fn open_waiting(handle: &AppHandle, name: String, original: Original) {
    let handle = handle.clone();
    tauri::async_runtime::spawn(async move {
        let app = handle.state::<App>();
        let added = finish(&handle, &app, name, Ok(Stored::Original(original))).await;
        open_later(&handle, added);
    });
}

/// Asks the interface to open a book.
fn open_later(handle: &AppHandle, added: AddedFile) {
    let app = handle.state::<App>();
    let told = app.open_later(added).map(|()| handle.emit(BOOK_OPENED, ()));
    if !matches!(told, Ok(Ok(()))) {
        eprintln!("The window did not get the book: {told:?}");
    }
}

/// Adds the files that the person dropped on the window and tells the interface.
pub fn add_dropped(handle: &AppHandle, paths: Vec<PathBuf>) {
    let handle = handle.clone();
    tauri::async_runtime::spawn(async move {
        let results = add_files(&handle, &handle.state::<App>(), &paths).await;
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
            // A conversion takes time, and the next start wants the window at once.
            let handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                let added = add_file(&handle, &handle.state::<App>(), &file).await;
                open_later(&handle, added);
            });
        }
    });
}
