use std::path::PathBuf;

use readsonance_library::LibraryError;
use readsonance_models::ModelError;
use thiserror::Error;

/// Why the analysis cannot continue.
#[derive(Debug, Error)]
pub enum AnalysisError {
    /// The network or the server of the model failed.
    #[error("the download failed: {0}")]
    Network(#[from] reqwest::Error),
    /// The server gave an answer that is not the file.
    #[error("the server of the model answered with the status {0}")]
    Answer(u16),
    /// The system has no list of the certificates that it trusts.
    #[error("the system has no certificates")]
    Certificates,
    /// A downloaded file is not the expected one.
    #[error("the downloaded file is not the expected one")]
    Damaged,
    /// A file cannot be written.
    #[error("{path} cannot be used: {source}")]
    Io {
        /// The file or folder.
        path: PathBuf,
        /// The error of the system.
        source: std::io::Error,
    },
    /// The model cannot be used.
    #[error(transparent)]
    Model(#[from] ModelError),
    /// The book or its analysis cannot be read or stored.
    #[error(transparent)]
    Library(#[from] LibraryError),
    /// The thread of the analysis is gone.
    #[error("the analysis is not running")]
    Gone,
}
