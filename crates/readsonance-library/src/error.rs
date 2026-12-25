use std::path::PathBuf;

use readsonance_book::BookError;
use thiserror::Error;

/// Why the library cannot do something.
#[derive(Debug, Error)]
pub enum LibraryError {
    /// The database failed.
    #[error("the database failed: {0}")]
    Database(#[from] sqlx::Error),
    /// The database cannot move to the version of this app.
    #[error("the database cannot be prepared: {0}")]
    Migration(#[from] sqlx::migrate::MigrateError),
    /// A file or folder of the library cannot be used.
    #[error("{path} cannot be used: {source}")]
    Io {
        /// The file or folder.
        path: PathBuf,
        /// The error of the system.
        source: std::io::Error,
    },
    /// The file is not a book that the app can open.
    #[error(transparent)]
    Book(#[from] BookError),
    /// The file is larger than a book can be.
    #[error("the file is larger than {limit} bytes")]
    TooLarge {
        /// The limit in bytes.
        limit: u64,
    },
    /// The path of the folder is not valid text, so the database cannot keep it.
    #[error("the path of the folder is not valid text")]
    FolderName,
    /// The person has as many videos as the app keeps.
    #[error("there are already {limit} videos")]
    TooManyVideos {
        /// The limit.
        limit: usize,
    },
    /// The person has as many devices as the app keeps.
    #[error("there are already {limit} devices")]
    TooManyPeers {
        /// The limit.
        limit: usize,
    },
    /// The person does not trust the device, or not any more.
    #[error("the device is not paired")]
    UnknownPeer,
    /// A change of another device has a time that did not come yet.
    #[error("a change comes from the future, so the time of one device is wrong")]
    FromTheFuture,
    /// Another device sent more than a library can hold.
    #[error("the other device sent more than {limit} changes")]
    TooManyChanges {
        /// The limit.
        limit: i64,
    },
    /// The file from another device is not the book that it should be.
    #[error("the file is another book")]
    OtherBook,
    /// The library has no such book on this device.
    #[error("the book is not on this device")]
    UnknownBook,
    /// The database holds a value that this app did not write.
    #[error("the database holds a value that is not valid: {0}")]
    Value(&'static str),
    /// A value cannot be stored.
    #[error("the value cannot be stored: {0}")]
    Json(#[from] serde_json::Error),
    /// A background task stopped.
    #[error("a background task stopped: {0}")]
    Task(#[from] tokio::task::JoinError),
}
