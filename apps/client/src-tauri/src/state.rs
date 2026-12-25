//! What the app keeps while it runs.

use std::sync::{Mutex, MutexGuard};

use readsonance_analysis::Analysis;
use readsonance_library::{BookId, Library};

use crate::books::AddedFile;
use crate::error::{AppError, ErrorCode};
use crate::reading::BookArchive;

/// A book that the reader shows.
pub struct OpenArchive {
    /// The ID.
    pub book: BookId,
    /// Its files.
    pub archive: BookArchive,
}

/// The state of the app.
pub struct App {
    /// The library of this device.
    pub library: Library,
    /// The analysis of the open book.
    pub analysis: Analysis,
    /// The file that the system asked the app to open.
    pub opened_with: Option<AddedFile>,
    open: Mutex<Option<OpenArchive>>,
}

impl App {
    /// Creates the state at the start of the app.
    pub fn new(library: Library, analysis: Analysis, opened_with: Option<AddedFile>) -> Self {
        Self {
            library,
            analysis,
            opened_with,
            open: Mutex::new(None),
        }
    }

    /// Changes the open book.
    pub fn set_open(&self, book: Option<OpenArchive>) -> Result<(), AppError> {
        *self.lock()? = book;
        Ok(())
    }

    /// Uses the archive of the open book.
    pub fn with_open<T>(
        &self,
        book: &BookId,
        read: impl FnOnce(&mut BookArchive) -> T,
    ) -> Result<T, AppError> {
        match self.lock()?.as_mut() {
            Some(open) if open.book == *book => Ok(read(&mut open.archive)),
            _ => Err(AppError::new(ErrorCode::Request, "the book is not open")),
        }
    }

    fn lock(&self) -> Result<MutexGuard<'_, Option<OpenArchive>>, AppError> {
        self.open
            .lock()
            .map_err(|_| AppError::new(ErrorCode::Internal, "a command stopped in the middle"))
    }
}
