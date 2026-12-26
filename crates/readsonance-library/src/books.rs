use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use readsonance_book::{Archive, Book, Chapter, Format, Limits, Locator, Metadata};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::Row;

use crate::changes::{Kind, Writer, json_column};
use crate::conversions::{Copy, Original, Stored, Warning};
use crate::error::LibraryError;
use crate::id::BookId;
use crate::merge::rewritten;
use crate::positions::LOCATOR;
use crate::store::Library;

pub(crate) const BOOKS: &str = "books";
pub(crate) const COVERS: &str = "covers";
/// The end of the name of a copy that is not complete.
const UNFINISHED: &str = ".part";
const EPUB: &str = ".epub";
/// The end of the name of a file of another format, which stands next to its EPUB.
const ORIGINAL: &str = ".original";
const COPY_BUFFER: usize = 1 << 18;
/// How many copies this process made, so that each one has its own name.
static COPIES: AtomicU64 = AtomicU64::new(0);

pub(crate) const TITLE: &str = "title";
pub(crate) const AUTHORS: &str = "authors";
const LANGUAGE: &str = "language";
pub(crate) const ADDED: &str = "added";
pub(crate) const REMOVED: &str = "removed";
/// The person removed the book at the time of this field. The older places in it do not count any
/// more, also those that another device sends later.
pub(crate) const FORGOTTEN: &str = "forgotten";
/// The most authors of a book.
const MOST_AUTHORS: usize = 200;

/// The result of adding a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Added {
    /// The book.
    pub book: BookId,
    /// Whether the library did not have it on this device.
    pub new: bool,
}

/// A book in the list of the library.
#[derive(Clone, Debug, PartialEq)]
pub struct BookEntry {
    /// The ID.
    pub id: BookId,
    /// The title, when the book has one.
    pub title: Option<String>,
    /// The authors.
    pub authors: Vec<String>,
    /// The language tag of the book.
    pub language: Option<String>,
    /// How much of the text comes before the last place, from 0 to 1. Nothing if it was not opened.
    pub progress: Option<f32>,
    /// Whether the book has a cover.
    pub cover: bool,
    /// The format of the file that the person added.
    pub format: Format,
    /// What its conversion could not keep.
    pub warnings: Vec<Warning>,
}

/// One section of a book.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionEntry {
    /// The path in the archive.
    pub path: String,
    /// The number of counted characters.
    pub length: u32,
}

/// What a reader needs to open a book.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contents {
    /// The sections in the reading order. The index of a [`Locator`] points here.
    pub sections: Vec<SectionEntry>,
    /// The table of contents.
    pub chapters: Vec<Chapter>,
    /// The format of the file that the person added.
    pub format: Format,
}

/// What the app keeps about the text of a book.
pub(crate) struct Content {
    metadata: Metadata,
    sections: Vec<SectionEntry>,
    chapters: Vec<Chapter>,
    cover: Option<(String, Vec<u8>)>,
}

/// A book that is ready for its place in the library.
pub(crate) struct NewBook {
    pub(crate) id: BookId,
    /// The EPUB.
    pub(crate) copy: Copy,
    /// The size of the file that the person added.
    pub(crate) bytes: u64,
    pub(crate) content: Content,
    /// Whether it comes from another device, which already told what the book is.
    pub(crate) has_arrived: bool,
    /// The file of another format that the EPUB comes from, with its format, the version of the
    /// converter and what it could not keep.
    pub(crate) original: Option<(Copy, Format, u32, Vec<Warning>)>,
}

/// The text of a value that another device sent for a field of this file.
pub(crate) fn checked(field: &str, value: &Value) -> Option<String> {
    match field {
        TITLE | LANGUAGE => rewritten::<Option<String>>(value, |_| true),
        AUTHORS => rewritten::<Vec<String>>(value, |authors| authors.len() <= MOST_AUTHORS),
        ADDED => rewritten::<u64>(value, |_| true),
        REMOVED => rewritten::<bool>(value, |_| true),
        FORGOTTEN => rewritten::<bool>(value, |forgotten| *forgotten),
        _ => None,
    }
}

impl Library {
    /// Copies a file into the library. A file of another format comes back, because it needs a
    /// conversion first.
    ///
    /// # Errors
    ///
    /// The file cannot be read or is not a book that the app can open. Then nothing is stored.
    pub async fn add(&self, source: &Path) -> Result<Stored, LibraryError> {
        let file = open_source(source)?;
        self.store_file(file, source, None).await
    }

    /// Copies an open file into the library. A phone gives some files only in this way.
    ///
    /// # Errors
    ///
    /// The same as [`Library::add`]. The name is for the error, and for a book without a title.
    pub async fn add_open(&self, file: File, name: &Path) -> Result<Stored, LibraryError> {
        self.store_file(file, name, None).await
    }

    /// Stores a file as a book. One that comes from another device must be the expected book, whose
    /// texts are already here.
    pub(crate) async fn store_file(
        &self,
        file: File,
        source: &Path,
        expected: Option<&BookId>,
    ) -> Result<Stored, LibraryError> {
        // Two copies of the same book at once would replace the file of each other.
        let _adding = self.files.lock().await;
        let (copy, limits, path) = (
            Copy::new(self.new_copy()),
            self.limits.clone(),
            source.to_owned(),
        );
        let (id, bytes, copy, format) = tokio::task::spawn_blocking(move || {
            let (id, bytes) = copy_and_hash(file, &path, copy.path(), limits.total_bytes)?;
            let format = Format::of(BufReader::new(copy.open()?), &limits)?;
            Ok::<_, LibraryError>((id, bytes, copy, format))
        })
        .await??;
        if expected.is_some_and(|expected| *expected != id) {
            return Err(LibraryError::OtherBook);
        }
        let has_arrived = expected.is_some();
        if format == Format::Epub {
            let limits = self.limits.clone();
            let read = move || Ok::<_, LibraryError>((read_book(&copy, &limits)?, copy));
            let (content, copy) = tokio::task::spawn_blocking(read).await??;
            let book = NewBook {
                id,
                copy,
                bytes,
                content,
                has_arrived,
                original: None,
            };
            return Ok(Stored::Added(self.keep_book(book).await?));
        }
        if self.has_file(&id).await? {
            if !has_arrived {
                let mut writer = self.writer().await?;
                writer
                    .renew(Kind::Book, id.as_str(), REMOVED, &false)
                    .await?;
                writer.commit().await?;
            }
            return Ok(Stored::Added(Added {
                book: id,
                new: false,
            }));
        }
        if bytes > self.limits.converted_bytes {
            return Err(LibraryError::TooLarge {
                limit: self.limits.converted_bytes,
            });
        }
        Ok(Stored::Original(Original {
            name: self.name_of(&id, source, has_arrived).await?,
            book: id,
            format,
            copy,
            bytes,
            has_arrived,
        }))
    }

    /// Gives a book its place in the library. The caller holds the lock of the files.
    pub(crate) async fn keep_book(&self, book: NewBook) -> Result<Added, LibraryError> {
        let new = !self.has_file(&book.id).await?;
        let record = book.id.as_str();
        let metadata = book.content.metadata;
        let mut authors = metadata.authors;
        authors.truncate(MOST_AUTHORS);

        let mut writer = self.writer().await?;
        if !book.has_arrived {
            writer
                .set(Kind::Book, record, TITLE, &metadata.title)
                .await?;
            writer.set(Kind::Book, record, AUTHORS, &authors).await?;
            writer
                .set(Kind::Book, record, LANGUAGE, &metadata.language)
                .await?;
            // A removal on another device that did not arrive yet is older than this.
            writer.renew(Kind::Book, record, REMOVED, &false).await?;
            if new {
                let now = self.time.now();
                writer.set(Kind::Book, record, ADDED, &now).await?;
            }
        }
        let (original, format, converter, warnings) = match book.original {
            Some((copy, format, converter, warnings)) => {
                (Some(copy), format, Some(converter), warnings)
            }
            None => (None, Format::Epub, None, Vec::new()),
        };
        sqlx::query(
            "INSERT OR REPLACE INTO book_files
                 (book, bytes, sections, chapters, cover, format, converter, warnings)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(record)
        .bind(book.bytes.cast_signed())
        .bind(serde_json::to_string(&book.content.sections)?)
        .bind(serde_json::to_string(&book.content.chapters)?)
        .bind(
            book.content
                .cover
                .as_ref()
                .map(|(media_type, _)| media_type),
        )
        .bind(format.as_str())
        .bind(converter)
        .bind(serde_json::to_string(&warnings)?)
        .execute(writer.connection())
        .await?;

        if let Some((_, image)) = &book.content.cover {
            let path = self.cover_path(&book.id);
            std::fs::write(&path, image).map_err(|source| LibraryError::Io { path, source })?;
        }
        if let Some(original) = original {
            original.keep(self.original_path(&book.id))?;
        }
        book.copy.keep(self.book_path(&book.id))?;
        writer.commit().await?;
        Ok(Added { book: book.id, new })
    }

    /// The books whose file is on this device, the last read or added first.
    ///
    /// # Errors
    ///
    /// The database fails or holds a wrong value.
    pub async fn books(&self) -> Result<Vec<BookEntry>, LibraryError> {
        let rows = sqlx::query(
            "SELECT file.book, file.sections, file.cover, file.format, file.warnings,
                    title.value AS title, authors.value AS authors, language.value AS language,
                    place.value AS place, max(added.clock, coalesce(place.clock, 0)) AS used
             FROM book_files AS file
             JOIN fields AS added
               ON added.kind = 'book' AND added.record = file.book AND added.field = 'added'
             LEFT JOIN fields AS title
               ON title.kind = 'book' AND title.record = file.book AND title.field = 'title'
             LEFT JOIN fields AS authors
               ON authors.kind = 'book' AND authors.record = file.book AND authors.field = 'authors'
             LEFT JOIN fields AS language
               ON language.kind = 'book' AND language.record = file.book
              AND language.field = 'language'
             LEFT JOIN fields AS removed
               ON removed.kind = 'book' AND removed.record = file.book AND removed.field = 'removed'
             LEFT JOIN fields AS place
               ON place.kind = 'position' AND place.record = file.book || '/' || ?
              AND place.field = ?
              AND place.clock > coalesce(
                  (SELECT clock FROM fields
                   WHERE kind = 'book' AND record = file.book AND field = ?), -1)
             WHERE coalesce(removed.value, 'false') = 'false'
             ORDER BY used DESC, file.book",
        )
        .bind(self.device.as_str())
        .bind(LOCATOR)
        .bind(FORGOTTEN)
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|row| {
                let sections: Vec<SectionEntry> =
                    json_column(row, "sections")?.ok_or(LibraryError::Value("sections"))?;
                let place: Option<Locator> = json_column(row, "place")?;
                Ok(BookEntry {
                    id: BookId::try_from(row.try_get::<String, _>("book")?)
                        .map_err(|_| LibraryError::Value("book"))?,
                    title: json_column::<Option<String>>(row, "title")?.flatten(),
                    authors: json_column(row, "authors")?.unwrap_or_default(),
                    language: json_column::<Option<String>>(row, "language")?.flatten(),
                    progress: place.map(|place| progress(&sections, &place)),
                    cover: row.try_get::<Option<String>, _>("cover")?.is_some(),
                    format: Format::from_name(row.try_get("format")?)
                        .ok_or(LibraryError::Value("format"))?,
                    warnings: json_column(row, "warnings")?
                        .ok_or(LibraryError::Value("warnings"))?,
                })
            })
            .collect()
    }

    /// The sections and the table of contents of a book.
    ///
    /// # Errors
    ///
    /// The book is not on this device, or the database fails.
    pub async fn contents(&self, book: &BookId) -> Result<Contents, LibraryError> {
        let row = sqlx::query("SELECT sections, chapters, format FROM book_files WHERE book = ?")
            .bind(book.as_str())
            .fetch_optional(&self.pool)
            .await?
            .ok_or(LibraryError::UnknownBook)?;
        Ok(Contents {
            sections: json_column(&row, "sections")?.ok_or(LibraryError::Value("sections"))?,
            chapters: json_column(&row, "chapters")?.ok_or(LibraryError::Value("chapters"))?,
            format: Format::from_name(row.try_get("format")?)
                .ok_or(LibraryError::Value("format"))?,
        })
    }

    /// Opens the archive of a book, to read its files one by one.
    ///
    /// # Errors
    ///
    /// The book is not on this device, or its copy is damaged.
    pub fn archive(&self, book: &BookId) -> Result<Archive<BufReader<File>>, LibraryError> {
        let path = self.book_path(book);
        Ok(Archive::open(self.open_copy(&path)?, self.limits.clone())?)
    }

    /// Reads the text of a book.
    ///
    /// # Errors
    ///
    /// The book is not on this device, or its copy is damaged.
    pub fn text(&self, book: &BookId) -> Result<Book, LibraryError> {
        let path = self.book_path(book);
        Ok(Book::read(self.open_copy(&path)?, self.limits.clone())?)
    }

    /// The image of the cover and its media type.
    ///
    /// # Errors
    ///
    /// The database fails, or the image cannot be read.
    pub async fn cover(&self, book: &BookId) -> Result<Option<(String, Vec<u8>)>, LibraryError> {
        let media_type: Option<Option<String>> =
            sqlx::query_scalar("SELECT cover FROM book_files WHERE book = ?")
                .bind(book.as_str())
                .fetch_optional(&self.pool)
                .await?;
        let Some(media_type) = media_type.flatten() else {
            return Ok(None);
        };
        let path = self.cover_path(book);
        let image = std::fs::read(&path).map_err(|source| LibraryError::Io { path, source })?;
        Ok(Some((media_type, image)))
    }

    /// Removes a book from the library of the person, with its place in it and the copy on this
    /// device. The file that the person added stays where it is.
    ///
    /// # Errors
    ///
    /// The database fails, or a file cannot be deleted.
    pub async fn remove(&self, book: &BookId) -> Result<(), LibraryError> {
        let _removing = self.files.lock().await;
        let mut writer = self.writer().await?;
        writer
            .set(Kind::Book, book.as_str(), REMOVED, &true)
            .await?;
        writer
            .renew(Kind::Book, book.as_str(), FORGOTTEN, &true)
            .await?;
        forget_copy(book, &mut writer).await?;
        writer.commit().await?;
        self.delete_copy(book)
    }

    /// Deletes the copies of the books that the person removed on another device, except the one
    /// that is open. Says which ones. What arrived of such a book goes too.
    ///
    /// # Errors
    ///
    /// The database fails, or a file cannot be deleted.
    pub async fn delete_removed(&self, open: Option<&BookId>) -> Result<Vec<BookId>, LibraryError> {
        let _removing = self.files.lock().await;
        let mut writer = self.writer().await?;
        let removed: Vec<String> = sqlx::query_scalar(
            "SELECT file.book FROM book_files AS file JOIN fields AS removed
             ON removed.kind = ? AND removed.record = file.book AND removed.field = ?
             WHERE removed.value = 'true'",
        )
        .bind(Kind::Book.as_str())
        .bind(REMOVED)
        .fetch_all(writer.connection())
        .await?;
        let mut deleted = Vec::new();
        for book in removed {
            let book = BookId::try_from(book).map_err(|_| LibraryError::Value("book"))?;
            if open != Some(&book) {
                forget_copy(&book, &mut writer).await?;
                deleted.push(book);
            }
        }
        let mut stopped = Vec::new();
        for book in self.arriving_books()? {
            let is_removed: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM fields
                 WHERE kind = ? AND record = ? AND field = ? AND value = 'true')",
            )
            .bind(Kind::Book.as_str())
            .bind(book.as_str())
            .bind(REMOVED)
            .fetch_one(writer.connection())
            .await?;
            if is_removed && open != Some(&book) {
                stopped.push(book);
            }
        }
        writer.commit().await?;
        // A file that cannot go now goes at the next start, and the others do not wait for it.
        let results: Vec<_> = deleted
            .iter()
            .chain(&stopped)
            .map(|book| self.delete_copy(book))
            .collect();
        results.into_iter().collect::<Result<(), _>>()?;
        Ok(deleted)
    }

    fn delete_copy(&self, book: &BookId) -> Result<(), LibraryError> {
        let paths = [
            self.book_path(book),
            self.original_path(book),
            self.cover_path(book),
            self.arriving_path(book),
        ];
        for path in paths {
            match std::fs::remove_file(&path) {
                Err(source) if source.kind() != std::io::ErrorKind::NotFound => {
                    return Err(LibraryError::Io { path, source });
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Deletes what a crash left: copies without an end, and files of books that are not on this
    /// device any more. A file that arrives in parts stays, because it can go on.
    pub(crate) async fn remove_leftovers(&self) -> Result<(), LibraryError> {
        let known: HashSet<String> = sqlx::query_scalar("SELECT book FROM book_files")
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .collect();
        let is_lost = |book: &str| {
            BookId::try_from(book.to_owned()).is_ok_and(|book| !known.contains(book.as_str()))
        };
        for (folder, suffixes) in [(BOOKS, [EPUB, ORIGINAL].as_slice()), (COVERS, &[""])] {
            let folder = self.folder.join(folder);
            let error = |source| LibraryError::Io {
                path: folder.clone(),
                source,
            };
            for entry in std::fs::read_dir(&folder).map_err(error)? {
                let path = entry.map_err(error)?.path();
                let Some(name) = path.file_name().and_then(OsStr::to_str) else {
                    continue;
                };
                let mut books = suffixes.iter().filter_map(|end| name.strip_suffix(end));
                if name.ends_with(UNFINISHED) || books.any(is_lost) {
                    std::fs::remove_file(&path)
                        .map_err(|source| LibraryError::Io { path, source })?;
                }
            }
        }
        Ok(())
    }

    /// Says whether the file of a book is on this device.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn has_file(&self, book: &BookId) -> Result<bool, LibraryError> {
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM book_files WHERE book = ?")
            .bind(book.as_str())
            .fetch_one(&self.pool)
            .await?;
        Ok(count > 0)
    }

    pub(crate) fn open_copy(&self, path: &Path) -> Result<BufReader<File>, LibraryError> {
        let file = File::open(path).map_err(|source| match source.kind() {
            std::io::ErrorKind::NotFound => LibraryError::UnknownBook,
            _ => LibraryError::Io {
                path: path.to_owned(),
                source,
            },
        })?;
        Ok(BufReader::new(file))
    }

    pub(crate) fn book_path(&self, book: &BookId) -> PathBuf {
        self.folder.join(BOOKS).join(format!("{book}{EPUB}"))
    }

    pub(crate) fn original_path(&self, book: &BookId) -> PathBuf {
        self.folder.join(BOOKS).join(format!("{book}{ORIGINAL}"))
    }

    fn cover_path(&self, book: &BookId) -> PathBuf {
        self.folder.join(COVERS).join(book.as_str())
    }

    /// A name for a new copy, next to its final place.
    pub(crate) fn new_copy(&self) -> PathBuf {
        self.folder.join(BOOKS).join(format!(
            "{}-{}{UNFINISHED}",
            std::process::id(),
            COPIES.fetch_add(1, Ordering::Relaxed)
        ))
    }
}

/// Reads an EPUB of the library. The copy is what counts, because the file of the person can change
/// while the app reads it.
pub(crate) fn read_book(copy: &Copy, limits: &Limits) -> Result<Content, LibraryError> {
    let book = Book::read(BufReader::new(copy.open()?), limits.clone())?;
    let mut sections = Vec::with_capacity(book.sections.len());
    for section in &book.sections {
        sections.push(SectionEntry {
            path: section.path.clone(),
            length: section.length(),
        });
    }
    let cover = match &book.metadata.cover {
        Some(path) => {
            let mut archive = Archive::open(BufReader::new(copy.open()?), limits.clone())?;
            // A book without its cover is still a good book.
            archive
                .read(path)
                .ok()
                .and_then(|image| Some((image_type(&image)?.to_owned(), image)))
        }
        None => None,
    };
    Ok(Content {
        chapters: book.contents(),
        metadata: book.metadata,
        sections,
        cover,
    })
}

/// Forgets the copy of a book on this device, with its analysis.
async fn forget_copy(book: &BookId, writer: &mut Writer) -> Result<(), LibraryError> {
    sqlx::query("DELETE FROM book_files WHERE book = ?")
        .bind(book.as_str())
        .execute(writer.connection())
        .await?;
    crate::analysis::remove(book, writer.connection()).await
}

/// How much of the text comes before a place, from 0 to 1.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "a progress bar needs few digits"
)]
fn progress(sections: &[SectionEntry], place: &Locator) -> f32 {
    let total: u64 = sections
        .iter()
        .map(|section| u64::from(section.length))
        .sum();
    let before: u64 = sections
        .iter()
        .take(place.section as usize)
        .map(|section| u64::from(section.length))
        .sum();
    if total == 0 {
        return 0.0;
    }
    ((before + u64::from(place.offset)) as f64 / total as f64).min(1.0) as f32
}

pub(crate) fn open_source(path: &Path) -> Result<File, LibraryError> {
    File::open(path).map_err(|source| LibraryError::Io {
        path: path.to_owned(),
        source,
    })
}

fn copy_and_hash(
    mut input: File,
    source: &Path,
    copy: &Path,
    limit: u64,
) -> Result<(BookId, u64), LibraryError> {
    let reading = |error| LibraryError::Io {
        path: source.to_owned(),
        source: error,
    };
    let writing = |error| LibraryError::Io {
        path: copy.to_owned(),
        source: error,
    };
    if input.metadata().map_err(reading)?.len() > limit {
        return Err(LibraryError::TooLarge { limit });
    }
    let mut output = File::create_new(copy).map_err(writing)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; COPY_BUFFER];
    let mut bytes = 0_u64;
    loop {
        let count = input.read(&mut buffer).map_err(reading)?;
        if count == 0 {
            break;
        }
        bytes += count as u64;
        if bytes > limit {
            return Err(LibraryError::TooLarge { limit });
        }
        hash.update(&buffer[..count]);
        output.write_all(&buffer[..count]).map_err(writing)?;
    }
    output.sync_all().map_err(writing)?;
    let digest: String = hash
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let id = BookId::try_from(digest).map_err(|_| LibraryError::Value("hash"))?;
    Ok((id, bytes))
}

/// The media type of an image, from its first bytes. Only types that cannot hold a script pass.
fn image_type(image: &[u8]) -> Option<&'static str> {
    match image {
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("image/webp"),
        _ => None,
    }
}
