//! The books that are only on another device of the person, and how their files arrive.

use std::fs::File;
use std::path::PathBuf;

use serde::Serialize;
use sqlx::Row;

use crate::books::{ADDED, AUTHORS, BOOKS, REMOVED, TITLE};
use crate::changes::{Kind, json_column};
use crate::error::LibraryError;
use crate::id::BookId;
use crate::store::Library;

/// The end of the name of a file that is still arriving. It stays after a restart, so that the rest
/// can follow.
const ARRIVING: &str = ".arriving";

/// A book of the person whose file is not on this device.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BookElsewhere {
    /// The ID.
    pub id: BookId,
    /// The title, when the book has one.
    pub title: Option<String>,
    /// The authors.
    pub authors: Vec<String>,
}

impl Library {
    /// The books that the person added on another device and that have no file here, the last added
    /// first.
    ///
    /// # Errors
    ///
    /// The database fails or holds a wrong value.
    pub async fn books_elsewhere(&self) -> Result<Vec<BookElsewhere>, LibraryError> {
        let rows = sqlx::query(
            "SELECT added.record AS book, title.value AS title, authors.value AS authors
             FROM fields AS added
             LEFT JOIN fields AS title
               ON title.kind = added.kind AND title.record = added.record AND title.field = ?2
             LEFT JOIN fields AS authors
               ON authors.kind = added.kind AND authors.record = added.record
              AND authors.field = ?3
             LEFT JOIN fields AS removed
               ON removed.kind = added.kind AND removed.record = added.record
              AND removed.field = ?4
             WHERE added.kind = ?1 AND added.field = ?5
               AND coalesce(removed.value, 'false') = 'false'
               AND added.record NOT IN (SELECT book FROM book_files)
             ORDER BY added.clock DESC, added.record",
        )
        .bind(Kind::Book.as_str())
        .bind(TITLE)
        .bind(AUTHORS)
        .bind(REMOVED)
        .bind(ADDED)
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|row| {
                Ok(BookElsewhere {
                    id: BookId::try_from(row.try_get::<String, _>("book")?)
                        .map_err(|_| LibraryError::Value("book"))?,
                    title: json_column::<Option<String>>(row, "title")?.flatten(),
                    authors: json_column(row, "authors")?.unwrap_or_default(),
                })
            })
            .collect()
    }

    /// The size of the largest book file that this device accepts, in bytes.
    pub fn largest_book(&self) -> u64 {
        self.limits.total_bytes
    }

    /// The file of a book, to give it to another device, and its size in bytes.
    ///
    /// # Errors
    ///
    /// The book is not on this device, or its file cannot be read.
    pub async fn book_file(&self, book: &BookId) -> Result<(File, u64), LibraryError> {
        if !self.has_file(book).await? {
            return Err(LibraryError::UnknownBook);
        }
        let path = self.book_path(book);
        let open = || {
            let file = File::open(&path)?;
            let bytes = file.metadata()?.len();
            Ok((file, bytes))
        };
        open().map_err(|source| LibraryError::Io { path, source })
    }

    /// The file where a book arrives from another device, and how many bytes of it are here. What
    /// is written goes to its end.
    ///
    /// # Errors
    ///
    /// The file cannot be used.
    pub fn arriving_file(&self, book: &BookId) -> Result<(File, u64), LibraryError> {
        let path = self.arriving_path(book);
        let open = || {
            let file = File::options().append(true).create(true).open(&path)?;
            let bytes = file.metadata()?.len();
            Ok((file, bytes))
        };
        open().map_err(|source| LibraryError::Io { path, source })
    }

    /// Adds a book whose file arrived complete.
    ///
    /// # Errors
    ///
    /// The file is not the expected book, or it cannot be stored. It does not stay, because more
    /// bytes cannot make it right.
    pub async fn finish_arrival(&self, book: &BookId) -> Result<(), LibraryError> {
        let path = self.arriving_path(book);
        let stored = self.store_file(&path, Some(book)).await;
        std::fs::remove_file(&path).map_err(|source| LibraryError::Io { path, source })?;
        stored.map(|_| ())
    }

    pub(crate) fn arriving_path(&self, book: &BookId) -> PathBuf {
        self.folder.join(BOOKS).join(format!("{book}{ARRIVING}"))
    }
}
