use std::path::PathBuf;

use readsonance_library::LibraryError;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Why another device does not do what this one asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Refusal {
    /// The person did not pair the devices, or removed this one from the other.
    Unpaired,
    /// The code is wrong, too old or already used.
    Code,
    /// The times of the devices are too different.
    Time,
    /// The book is not on that device.
    NoBook,
    /// That device cannot do it now.
    Failed,
}

/// Why this device cannot work with another one.
#[derive(Debug, Error)]
pub enum SyncError {
    /// The library of this device failed.
    #[error(transparent)]
    Library(#[from] LibraryError),
    /// The connection failed or ended.
    #[error("the connection failed: {0}")]
    Connection(#[from] std::io::Error),
    /// The encryption of the connection cannot be prepared.
    #[error("the encryption cannot be prepared: {0}")]
    Encryption(#[from] rustls::Error),
    /// The key of this device cannot be made.
    #[error("the key of this device cannot be made: {0}")]
    Key(#[from] rcgen::Error),
    /// The system gives no random numbers.
    #[error("the system gives no random numbers: {0}")]
    Random(#[from] getrandom::Error),
    /// The file with the key of this device cannot be used.
    #[error("{path} cannot be used: {source}")]
    File {
        /// The file.
        path: PathBuf,
        /// The error of the system.
        source: std::io::Error,
    },
    /// The other device did not answer in time.
    #[error("the other device does not answer")]
    Silence,
    /// The other device sent more than a message can hold.
    #[error("a message is larger than {limit} bytes")]
    TooLarge {
        /// The limit in bytes.
        limit: usize,
    },
    /// The other device sent something that this version does not understand.
    #[error("a message is not valid: {0}")]
    Message(#[from] serde_json::Error),
    /// The other device sent something that breaks the rules.
    #[error("the other device sent a wrong {0}")]
    Wrong(&'static str),
    /// The other device has another version of the app.
    #[error("the other device has another version of the app")]
    Version,
    /// The other device said no.
    #[error("the other device refused: {0:?}")]
    Refused(Refusal),
    /// The address is not of the local network.
    #[error("the address is not of the local network")]
    Address,
    /// No device on the network shows the code.
    #[error("no device shows the code")]
    NotFound,
    /// The text is not a code for pairing.
    #[error("the text is not a code")]
    NotACode,
}
