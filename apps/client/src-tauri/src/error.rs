//! Errors in the form that the interface can translate.

use readsonance_book::BookError;
use readsonance_library::LibraryError;
use serde::Serialize;

/// Why a command failed. The interface has a text for each code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorCode {
    /// The file is not a book, or it is damaged.
    NotABook,
    /// The file has DRM.
    Protected,
    /// Only Kindle can read the format of the file.
    ClosedKindle,
    /// The file needs a password.
    Password,
    /// The file is a PDF that has only pictures.
    NoText,
    /// The person stopped the conversion of the file.
    Stopped,
    /// The file breaks a limit of size or count.
    TooLarge,
    /// The file or folder cannot be read or written.
    File,
    /// There is no place for one more video.
    TooManyVideos,
    /// The book is not on this device.
    UnknownBook,
    /// The folder is not on the storage of the phone.
    #[cfg(mobile)]
    FolderOutside,
    /// The browser of the person cannot be set up or opened.
    Browser,
    /// The text is not an address of a device.
    Address,
    /// The interface sent something that is not valid.
    Request,
    /// Something inside the app failed.
    Internal,
}

/// An error for the interface.
#[derive(Clone, Debug, Serialize)]
pub struct AppError {
    code: ErrorCode,
    /// The technical reason, for the log and for a report of the person.
    detail: String,
}

impl AppError {
    /// Whether the content of a file causes the error, so that another attempt ends the same.
    pub const fn is_of_file(&self) -> bool {
        matches!(
            self.code,
            ErrorCode::NotABook | ErrorCode::TooLarge | ErrorCode::Password | ErrorCode::NoText
        )
    }

    /// Creates an error with its technical reason.
    pub fn new(code: ErrorCode, detail: impl ToString) -> Self {
        Self {
            code,
            detail: detail.to_string(),
        }
    }
}

impl From<BookError> for AppError {
    fn from(error: BookError) -> Self {
        let code = match error {
            BookError::Drm => ErrorCode::Protected,
            BookError::ClosedKindle => ErrorCode::ClosedKindle,
            BookError::Limit { .. } => ErrorCode::TooLarge,
            BookError::Io(_) => ErrorCode::File,
            BookError::Archive(_)
            | BookError::Missing(_)
            | BookError::Path(_)
            | BookError::Structure(_) => ErrorCode::NotABook,
        };
        Self::new(code, error)
    }
}

impl From<LibraryError> for AppError {
    fn from(error: LibraryError) -> Self {
        let code = match error {
            LibraryError::Book(error) => return error.into(),
            LibraryError::Io { .. } | LibraryError::FolderName => ErrorCode::File,
            LibraryError::TooLarge { .. } => ErrorCode::TooLarge,
            LibraryError::TooManyVideos { .. } => ErrorCode::TooManyVideos,
            LibraryError::UnknownBook => ErrorCode::UnknownBook,
            LibraryError::TooManyPeers { .. }
            | LibraryError::UnknownPeer
            | LibraryError::FromTheFuture
            | LibraryError::OtherBook
            | LibraryError::TooManyChanges { .. }
            | LibraryError::Database(_)
            | LibraryError::Migration(_)
            | LibraryError::Value(_)
            | LibraryError::Json(_)
            | LibraryError::Task(_) => ErrorCode::Internal,
        };
        Self::new(code, error)
    }
}

impl From<tauri::Error> for AppError {
    fn from(error: tauri::Error) -> Self {
        Self::new(ErrorCode::Internal, error)
    }
}
