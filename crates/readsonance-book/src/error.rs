use thiserror::Error;

/// A limit that a book can break.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimitKind {
    /// Too many files.
    Entries,
    /// One file is too large.
    EntryBytes,
    /// All files together are too large.
    TotalBytes,
    /// A file grows too much when it is decompressed.
    CompressionRatio,
    /// A document has too many nodes.
    Nodes,
    /// A document has too many elements inside each other.
    Depth,
    /// An element has too many attributes, or a document has too much text in them.
    Attributes,
    /// The book has too many sections.
    Sections,
    /// The text of all sections together is too large.
    Text,
}

/// Why a book cannot be read.
#[derive(Debug, Error)]
pub enum BookError {
    /// The file is not a ZIP archive, or the archive is damaged.
    #[error("the file is not a valid EPUB archive: {0}")]
    Archive(#[from] zip::result::ZipError),
    /// Reading failed.
    #[error("the book cannot be read: {0}")]
    Io(#[from] std::io::Error),
    /// A file that the book needs is missing.
    #[error("the book has no file named {0}")]
    Missing(String),
    /// A path leaves the archive.
    #[error("the book uses a path that is not allowed: {0}")]
    Path(String),
    /// The structure is wrong.
    #[error("the book is damaged: {0}")]
    Structure(&'static str),
    /// The book asks for more than a limit allows.
    #[error("the book is too large or malicious ({kind:?} in {file})")]
    Limit {
        /// The limit.
        kind: LimitKind,
        /// The file that broke it.
        file: String,
    },
    /// The text is encrypted by a store.
    #[error("the book is protected with DRM")]
    Drm,
    /// The file has a format that only Kindle can read.
    #[error("the file has a format that only Kindle can read")]
    ClosedKindle,
}
