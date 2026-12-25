//! Results of the analysis. Another crate knows what they mean, so here they are only values with
//! the version of the method that made them.

use serde::Serialize;
use serde::de::DeserializeOwned;
use sqlx::SqliteConnection;

use crate::BookId;
use crate::error::LibraryError;
use crate::store::Library;

impl Library {
    /// The finished cue sheet of a book, when it comes from this version of the method.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn cue_sheet<T: DeserializeOwned>(
        &self,
        book: &BookId,
        method: u32,
    ) -> Result<Option<T>, LibraryError> {
        let text: Option<String> =
            sqlx::query_scalar("SELECT sheet FROM cue_sheets WHERE book = ? AND method = ?")
                .bind(book.as_str())
                .bind(method)
                .fetch_optional(&self.pool)
                .await?;
        // A sheet that this app cannot read counts as missing, so the analysis makes it again.
        Ok(text.and_then(|text| serde_json::from_str(&text).ok()))
    }

    /// Stores the finished cue sheet of a book and deletes the impressions that it comes from.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn save_cue_sheet(
        &self,
        book: &BookId,
        method: u32,
        sheet: &(impl Serialize + Sync),
    ) -> Result<(), LibraryError> {
        let text = serde_json::to_string(sheet)?;
        let mut change = self.pool.begin().await?;
        sqlx::query("INSERT OR REPLACE INTO cue_sheets (book, method, sheet) VALUES (?, ?, ?)")
            .bind(book.as_str())
            .bind(method)
            .bind(text)
            .execute(&mut *change)
            .await?;
        sqlx::query("DELETE FROM impressions WHERE book = ?")
            .bind(book.as_str())
            .execute(&mut *change)
            .await?;
        change.commit().await?;
        Ok(())
    }

    /// The books on this device without a finished cue sheet of this method.
    ///
    /// # Errors
    ///
    /// The database fails or holds a wrong value.
    pub async fn books_without_sheet(&self, method: u32) -> Result<Vec<BookId>, LibraryError> {
        let books: Vec<String> = sqlx::query_scalar(
            "SELECT book FROM book_files WHERE book NOT IN
             (SELECT book FROM cue_sheets WHERE method = ?) ORDER BY book",
        )
        .bind(method)
        .fetch_all(&self.pool)
        .await?;
        ids(books)
    }

    /// The books with a finished cue sheet of this method.
    ///
    /// # Errors
    ///
    /// The database fails or holds a wrong value.
    pub async fn books_with_sheet(&self, method: u32) -> Result<Vec<BookId>, LibraryError> {
        let books =
            sqlx::query_scalar("SELECT book FROM cue_sheets WHERE method = ? ORDER BY book")
                .bind(method)
                .fetch_all(&self.pool)
                .await?;
        ids(books)
    }

    /// The impressions of a book that is not finished, by the index of the passage.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn impressions(
        &self,
        book: &BookId,
        method: u32,
    ) -> Result<Vec<(u32, Vec<u8>)>, LibraryError> {
        Ok(sqlx::query_as(
            "SELECT passage, impression FROM impressions
             WHERE book = ? AND method = ? ORDER BY passage",
        )
        .bind(book.as_str())
        .bind(method)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Stores impressions of a book, by the index of the passage.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn save_impressions(
        &self,
        book: &BookId,
        method: u32,
        impressions: &[(u32, Vec<u8>)],
    ) -> Result<(), LibraryError> {
        let mut change = self.pool.begin().await?;
        // The work of an older method is of no use.
        sqlx::query("DELETE FROM impressions WHERE book = ? AND method <> ?")
            .bind(book.as_str())
            .bind(method)
            .execute(&mut *change)
            .await?;
        for (passage, impression) in impressions {
            sqlx::query(
                "INSERT OR REPLACE INTO impressions (book, method, passage, impression)
                 VALUES (?, ?, ?, ?)",
            )
            .bind(book.as_str())
            .bind(method)
            .bind(passage)
            .bind(impression)
            .execute(&mut *change)
            .await?;
        }
        change.commit().await?;
        Ok(())
    }
}

/// Deletes everything that the analysis knows about a book.
pub(crate) async fn remove(
    book: &BookId,
    connection: &mut SqliteConnection,
) -> Result<(), LibraryError> {
    sqlx::query("DELETE FROM impressions WHERE book = ?")
        .bind(book.as_str())
        .execute(&mut *connection)
        .await?;
    sqlx::query("DELETE FROM cue_sheets WHERE book = ?")
        .bind(book.as_str())
        .execute(connection)
        .await?;
    Ok(())
}

fn ids(books: Vec<String>) -> Result<Vec<BookId>, LibraryError> {
    let id = |book| BookId::try_from(book).map_err(|_| LibraryError::Value("book"));
    books.into_iter().map(id).collect()
}
