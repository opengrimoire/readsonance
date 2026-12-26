//! What the app keeps while it runs.

use std::sync::{Mutex, MutexGuard};

use readsonance_analysis::Analysis;
use readsonance_library::{BookId, Library};
use readsonance_sync::Devices;

use crate::books::AddedFile;
use crate::convert::Converter;
use crate::error::{AppError, ErrorCode};
use crate::music::Music;
use crate::reading::BookArchive;

/// A book that the reader shows.
pub struct OpenArchive {
    /// The ID.
    pub book: BookId,
    /// Its files.
    pub archive: BookArchive,
}

/// Which book is open. Commands to open and close can cross, so each one has the number of its
/// session, and a later session always wins.
struct Sessions<T> {
    last: u64,
    /// The last session is over.
    is_over: bool,
    open: Option<T>,
}

impl<T> Sessions<T> {
    const fn new() -> Self {
        Self {
            last: 0,
            is_over: true,
            open: None,
        }
    }

    /// Starts to open a book. Says whether the session is new.
    fn begin(&mut self, session: u64) -> bool {
        if session <= self.last {
            return false;
        }
        *self = Self {
            last: session,
            is_over: false,
            open: None,
        };
        true
    }

    /// Ends to open a book. Nothing happens when the session is over.
    fn finish(&mut self, session: u64, book: T) -> bool {
        if session != self.last || self.is_over {
            return false;
        }
        self.open = Some(book);
        true
    }

    /// Closes the book of a session, also when it is not open yet. Says whether it was the last one.
    fn close(&mut self, session: u64) -> bool {
        if session < self.last {
            return false;
        }
        *self = Self {
            last: session,
            is_over: true,
            open: None,
        };
        true
    }
}

/// The state of the app.
pub struct App {
    /// The library of this device.
    pub library: Library,
    /// The analysis of the open book.
    pub analysis: Analysis,
    /// The music and its player.
    pub music: Music,
    /// The other devices of the person.
    pub devices: Devices,
    /// The conversions of files of other formats.
    pub converter: Converter,
    /// The file that the system asked the app to open, until the interface takes it.
    opened_with: Mutex<Option<AddedFile>>,
    open: Mutex<Sessions<OpenArchive>>,
}

impl App {
    /// Creates the state at the start of the app.
    pub fn new(
        library: Library,
        analysis: Analysis,
        music: Music,
        devices: Devices,
        opened_with: Option<AddedFile>,
    ) -> Self {
        Self {
            library,
            analysis,
            music,
            devices,
            converter: Converter::default(),
            opened_with: Mutex::new(opened_with),
            open: Mutex::new(Sessions::new()),
        }
    }

    /// Takes the file that the system asked the app to open.
    pub fn take_opened(&self) -> Result<Option<AddedFile>, AppError> {
        Ok(self.opened_with.lock().map_err(|_| stopped())?.take())
    }

    /// Keeps a file that came after the start, until the interface takes it.
    pub fn open_later(&self, file: AddedFile) -> Result<(), AppError> {
        *self.opened_with.lock().map_err(|_| stopped())? = Some(file);
        Ok(())
    }

    /// Starts to open a book, and closes the one before.
    pub fn begin(&self, session: u64) -> Result<(), AppError> {
        if self.lock()?.begin(session) {
            Ok(())
        } else {
            Err(closed())
        }
    }

    /// Keeps the open book. `then` runs before another command can change it.
    pub fn finish(
        &self,
        session: u64,
        book: OpenArchive,
        then: impl FnOnce(),
    ) -> Result<(), AppError> {
        let mut sessions = self.lock()?;
        if !sessions.finish(session, book) {
            return Err(closed());
        }
        then();
        Ok(())
    }

    /// Closes the book of a session. `then` runs only when no newer book is open.
    pub fn close(&self, session: u64, then: impl FnOnce()) -> Result<(), AppError> {
        let mut sessions = self.lock()?;
        if sessions.close(session) {
            then();
        }
        Ok(())
    }

    /// The book that the reader shows.
    pub fn open_book(&self) -> Option<BookId> {
        // A command that stopped in the middle left no book to protect.
        let sessions = self.lock().ok()?;
        sessions.open.as_ref().map(|open| open.book.clone())
    }

    /// Uses the archive of the open book.
    pub fn with_open<T>(
        &self,
        book: &BookId,
        read: impl FnOnce(&mut BookArchive) -> T,
    ) -> Result<T, AppError> {
        match self.lock()?.open.as_mut() {
            Some(open) if open.book == *book => Ok(read(&mut open.archive)),
            _ => Err(closed()),
        }
    }

    fn lock(&self) -> Result<MutexGuard<'_, Sessions<OpenArchive>>, AppError> {
        self.open.lock().map_err(|_| stopped())
    }
}

fn stopped() -> AppError {
    AppError::new(ErrorCode::Internal, "a command stopped in the middle")
}

fn closed() -> AppError {
    AppError::new(ErrorCode::Request, "the book is not open")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_book_that_arrives_late_does_not_replace_a_newer_one() {
        let mut sessions = Sessions::new();
        assert!(sessions.begin(10));
        assert!(sessions.begin(20));
        assert!(sessions.finish(20, "new"));
        assert!(!sessions.finish(10, "old"));
        assert!(!sessions.close(10));
        assert_eq!(sessions.open, Some("new"));
        assert!(!sessions.begin(15));
    }

    #[test]
    fn a_book_that_closes_before_it_is_open_stays_closed() {
        let mut sessions = Sessions::new();
        assert!(sessions.begin(10));
        assert!(sessions.close(10));
        assert!(!sessions.finish(10, "book"));
        assert_eq!(sessions.open, None);
        // The command to close can even arrive first.
        assert!(sessions.close(20));
        assert!(!sessions.begin(20));
        assert!(sessions.begin(21));
        assert!(sessions.finish(21, "next"));
    }
}
