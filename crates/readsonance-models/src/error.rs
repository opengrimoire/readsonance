use std::path::PathBuf;

use thiserror::Error;

/// A model cannot be used.
#[derive(Debug, Error)]
pub enum ModelError {
    /// A file cannot be read.
    #[error("cannot read {path}: {source}")]
    Io {
        /// The file.
        path: PathBuf,
        /// The reason.
        source: std::io::Error,
    },
    /// A file does not have the expected content.
    #[error("{path} does not have the expected content")]
    Hash {
        /// The file.
        path: PathBuf,
    },
    /// The runtime library is missing or not compatible.
    #[error("cannot load the model runtime: {0}")]
    Runtime(String),
    /// The runtime refused the model or its input.
    #[error("the model failed: {0}")]
    Inference(#[from] ort::Error),
    /// The tokenizer refused its file or the text.
    #[error("the tokenizer failed: {0}")]
    Tokenizer(String),
    /// The files of the light classifiers do not match.
    #[error("the classifiers are not valid: {0}")]
    Heads(String),
    /// The model gave a result with an unexpected shape.
    #[error("the model gave an unexpected result")]
    Output,
}
