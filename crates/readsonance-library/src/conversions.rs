//! The way of a file of another format into the library.
//!
//! The library keeps the file of the person, because its hash is the ID of the book and because
//! another device wants the same file. Next to it stands an EPUB, which is what the app reads. Each
//! device makes its own EPUB, outside this crate.

use std::fs::File;
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use readsonance_book::{EpubWriter, Format, Outline};
use serde::{Deserialize, Serialize};

use crate::books::{Added, NewBook, TITLE, read_book};
use crate::changes::Kind;
use crate::error::LibraryError;
use crate::id::BookId;
use crate::store::Library;

/// The ends of names that say only the format.
const FORMAT_ENDS: [&str; 10] = [
    ".fb2.zip", ".epub", ".pdf", ".mobi", ".azw3", ".azw", ".prc", ".fb2", ".fbz", ".zip",
];

/// Something that a conversion could not keep as it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WarningKind {
    /// Pages that are a picture, because their text cannot be put in order.
    PicturePages,
    /// Pictures that are not in the book, because they are damaged or have an unknown format.
    LostPictures,
}

/// How many times a conversion could not keep something.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Warning {
    /// What it is.
    pub kind: WarningKind,
    /// How many there are.
    pub count: u32,
}

/// A file that disappears when nothing keeps it.
#[derive(Debug)]
pub(crate) struct Copy(PathBuf);

impl Copy {
    pub(crate) const fn new(path: PathBuf) -> Self {
        Self(path)
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }

    pub(crate) fn open(&self) -> Result<File, LibraryError> {
        File::open(&self.0).map_err(|source| LibraryError::Io {
            path: self.0.clone(),
            source,
        })
    }

    /// Gives the file its final place. Afterwards there is nothing left to delete.
    pub(crate) fn keep(self, path: PathBuf) -> Result<(), LibraryError> {
        std::fs::rename(&self.0, &path).map_err(|source| LibraryError::Io { path, source })
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        // It is gone when it got its final place. The next start of the app deletes what stays.
        std::fs::remove_file(&self.0).ok();
    }
}

/// A file of another format that waits for its conversion. It disappears when nothing uses it.
#[derive(Debug)]
pub struct Original {
    /// The ID of the book that it becomes.
    pub book: BookId,
    /// Its format.
    pub format: Format,
    /// The name for a book that does not say its title.
    pub name: String,
    pub(crate) copy: Copy,
    pub(crate) bytes: u64,
    /// Whether it comes from another device, which already told what the book is.
    pub(crate) has_arrived: bool,
}

/// The result of storing a file.
#[derive(Debug)]
pub enum Stored {
    /// The library has the book.
    Added(Added),
    /// The file needs a conversion.
    Original(Original),
}

impl Stored {
    /// The book, when it needed no conversion.
    pub fn added(self) -> Option<Added> {
        match self {
            Self::Added(added) => Some(added),
            Self::Original(_) => None,
        }
    }
}

/// An EPUB that a converter fills with its parts.
pub struct Conversion {
    original: Original,
    copy: Copy,
    writer: EpubWriter<BufWriter<File>>,
}

impl Conversion {
    /// Adds a page, a style, a picture or a font.
    ///
    /// # Errors
    ///
    /// The name is not valid, the book is too large, or the file cannot be written.
    pub fn add(&mut self, name: &str, content: &[u8]) -> Result<(), LibraryError> {
        Ok(self.writer.add(name, content)?)
    }

    /// Stops, and gives the file back for another attempt.
    pub fn stop(self) -> Original {
        self.original
    }
}

impl Library {
    /// Reads the file that a converter needs.
    ///
    /// # Errors
    ///
    /// The file cannot be read, or it is too large to convert.
    pub async fn original_content(&self, original: &Original) -> Result<Vec<u8>, LibraryError> {
        let file = BufReader::new(original.copy.open()?);
        self.content_of(file, original.format).await
    }

    /// Reads the file that a book came from, to show its pages.
    ///
    /// # Errors
    ///
    /// The book is not on this device or needed no conversion, or the file cannot be read.
    pub async fn original_of(&self, book: &BookId) -> Result<Vec<u8>, LibraryError> {
        let format = self.contents(book).await?.format;
        let file = self.open_copy(&self.original_path(book))?;
        self.content_of(file, format).await
    }

    async fn content_of(
        &self,
        file: BufReader<File>,
        format: Format,
    ) -> Result<Vec<u8>, LibraryError> {
        let limits = self.limits.clone();
        let read = move || format.content(file, &limits);
        Ok(tokio::task::spawn_blocking(read).await??)
    }

    /// Starts the EPUB of a file.
    ///
    /// # Errors
    ///
    /// The EPUB cannot be written.
    pub fn convert(&self, original: Original) -> Result<Conversion, LibraryError> {
        let copy = Copy::new(self.new_copy());
        let file = File::create_new(copy.path()).map_err(|source| LibraryError::Io {
            path: copy.path().to_owned(),
            source,
        })?;
        Ok(Conversion {
            original,
            copy,
            writer: EpubWriter::new(BufWriter::new(file), self.limits.clone())?,
        })
    }

    /// Ends the EPUB, reads it with the same care as a file from outside, and adds the book.
    /// `converter` is the version of the converter.
    ///
    /// # Errors
    ///
    /// The parts do not make a book, or it cannot be stored. Then nothing is stored.
    pub async fn finish_conversion(
        &self,
        conversion: Conversion,
        outline: Outline,
        converter: u32,
        warnings: Vec<Warning>,
    ) -> Result<Added, LibraryError> {
        let _adding = self.files.lock().await;
        let Conversion {
            original,
            copy,
            writer,
        } = conversion;
        let limits = self.limits.clone();
        let identifier = format!("urn:sha256:{}", original.book);
        let name = original.name.clone();
        let (copy, content) = tokio::task::spawn_blocking(move || {
            let failed = |source| LibraryError::Io {
                path: copy.path().to_owned(),
                source,
            };
            let mut file = writer.finish(&outline, &identifier, &name)?;
            file.flush().map_err(failed)?;
            file.get_ref().sync_all().map_err(failed)?;
            drop(file);
            let content = read_book(&copy, &limits)?;
            Ok::<_, LibraryError>((copy, content))
        })
        .await??;
        self.keep_book(NewBook {
            id: original.book,
            copy,
            bytes: original.bytes,
            content,
            has_arrived: original.has_arrived,
            original: Some((original.copy, original.format, converter, warnings)),
        })
        .await
    }

    /// The name of a book whose file has no title.
    pub(crate) async fn name_of(
        &self,
        book: &BookId,
        source: &Path,
        has_arrived: bool,
    ) -> Result<String, LibraryError> {
        if has_arrived {
            let title: Option<String> = sqlx::query_scalar(
                "SELECT value FROM fields WHERE kind = ? AND record = ? AND field = ?",
            )
            .bind(Kind::Book.as_str())
            .bind(book.as_str())
            .bind(TITLE)
            .fetch_optional(&self.pool)
            .await?;
            let title = title.map(|title| serde_json::from_str::<Option<String>>(&title));
            return Ok(title.transpose()?.flatten().unwrap_or_default());
        }
        let name = source.file_name().unwrap_or_default().to_string_lossy();
        Ok(without_format(&name).to_owned())
    }
}

/// The name of a file without the end that says its format.
fn without_format(name: &str) -> &str {
    let at = |end: &&str| {
        let start = name.len().checked_sub(end.len())?;
        name.get(start..)?
            .eq_ignore_ascii_case(end)
            .then_some(start)
    };
    let start = FORMAT_ENDS.iter().find_map(at).unwrap_or(name.len());
    name[..start].trim()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_only_the_format_from_a_name() {
        assert_eq!(without_format("A book.PDF"), "A book");
        assert_eq!(without_format("El árbol.fb2.zip"), "El árbol");
        assert_eq!(without_format("Mr. Smith"), "Mr. Smith");
        assert_eq!(without_format("ñ"), "ñ");
    }
}
