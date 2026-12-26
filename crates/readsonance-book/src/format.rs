//! What kind of file a book is, from its bytes and not from its name.

use std::io::{Read, Seek, SeekFrom};

use serde::{Deserialize, Serialize};

use crate::archive::{Archive, limit};
use crate::error::{BookError, LimitKind};
use crate::limits::Limits;

const ZIP: &[u8] = b"PK\x03\x04";
const PDF: &[u8] = b"%PDF-";
/// Readers accept a PDF with some other bytes before its start.
const PDF_START: usize = 1024;
const FICTION_BOOK: &[u8] = b"<FictionBook";
/// The start of the file where the formats are visible.
const START: u64 = 4096;
/// Where a Palm database says its type, and where it lists its records.
const PALM_TYPE: usize = 60;
const PALM_RECORDS: usize = 78;
const MOBI: &[u8] = b"BOOKMOBI";
/// Where the first record of a MOBI says how its text is encrypted.
const MOBI_ENCRYPTION: u64 = 12;
/// How the Kindle formats begin that have no public description: KFX, its protected form and Topaz.
const CLOSED_KINDLE: [&[u8]; 3] = [b"CONT\x02\x00", b"\xEADRMION\xEE", b"TPZ"];
const CONTAINER: &str = "META-INF/container.xml";
const FB2_FILE: &str = ".fb2";

/// A format that the app can open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Format {
    /// The format of the reader. It needs no conversion.
    Epub,
    /// `FictionBook`, alone or inside a ZIP archive.
    Fb2,
    /// MOBI, and the AZW3 that came after it.
    Mobi,
    /// PDF.
    Pdf,
}

impl Format {
    /// The name in the library.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Epub => "epub",
            Self::Fb2 => "fb2",
            Self::Mobi => "mobi",
            Self::Pdf => "pdf",
        }
    }

    /// The format with a name of [`Format::as_str`].
    pub fn from_name(name: &str) -> Option<Self> {
        let formats = [Self::Epub, Self::Fb2, Self::Mobi, Self::Pdf];
        formats.into_iter().find(|format| format.as_str() == name)
    }

    /// Finds the format of a file. One that looks like nothing known counts as an EPUB, whose
    /// reader then says what is wrong.
    ///
    /// # Errors
    ///
    /// The file cannot be read, its text is encrypted, or it has a format of Kindle that only
    /// Kindle can read.
    pub fn of<R: Read + Seek>(mut file: R, limits: &Limits) -> Result<Self, BookError> {
        file.rewind()?;
        let mut start = Vec::new();
        (&mut file).take(START).read_to_end(&mut start)?;
        if start.starts_with(ZIP) {
            let archive = Archive::open(file, limits.clone())?;
            let is_fb2 = !archive.contains(CONTAINER) && fb2_file(&archive).is_some();
            return Ok(if is_fb2 { Self::Fb2 } else { Self::Epub });
        }
        if CLOSED_KINDLE.iter().any(|kind| start.starts_with(kind)) {
            return Err(BookError::ClosedKindle);
        }
        if start
            .get(PALM_TYPE..)
            .is_some_and(|at| at.starts_with(MOBI))
        {
            return if is_encrypted(&mut file, &start)? {
                Err(BookError::Drm)
            } else {
                Ok(Self::Mobi)
            };
        }
        let contains =
            |part: &[u8], wanted: &[u8]| part.windows(wanted.len()).any(|window| window == wanted);
        if contains(&start[..start.len().min(PDF_START)], PDF) {
            return Ok(Self::Pdf);
        }
        // UTF-16 has a zero in every second byte of these letters.
        let letters: Vec<u8> = start.iter().copied().filter(|byte| *byte != 0).collect();
        if contains(&letters, FICTION_BOOK) {
            return Ok(Self::Fb2);
        }
        Ok(Self::Epub)
    }

    /// Reads the file that a converter needs. An archive with an FB2 gives the FB2.
    ///
    /// # Errors
    ///
    /// The file cannot be read, or it is larger than [`Limits::converted_bytes`].
    pub fn content<R: Read + Seek>(
        self,
        mut file: R,
        limits: &Limits,
    ) -> Result<Vec<u8>, BookError> {
        let most = limits.converted_bytes;
        file.rewind()?;
        let mut start = Vec::new();
        (&mut file).take(ZIP.len() as u64).read_to_end(&mut start)?;
        if self == Self::Fb2 && start == ZIP {
            let limits = Limits {
                entry_bytes: most.min(limits.entry_bytes),
                ..limits.clone()
            };
            let mut archive = Archive::open(file, limits)?;
            let name = fb2_file(&archive).ok_or(BookError::Structure("the archive has no book"))?;
            return archive.read(&name);
        }
        file.rewind()?;
        let mut content = Vec::new();
        file.take(most.saturating_add(1))
            .read_to_end(&mut content)?;
        if content.len() as u64 > most {
            return Err(limit(LimitKind::TotalBytes, "the original"));
        }
        Ok(content)
    }
}

/// The first book in an archive, in the order of its name.
fn fb2_file<R: Read + Seek>(archive: &Archive<R>) -> Option<String> {
    let names = archive.names().into_iter();
    names
        .filter(|name| name.to_ascii_lowercase().ends_with(FB2_FILE))
        .min()
}

/// Whether a MOBI says that its text is encrypted.
fn is_encrypted<R: Read + Seek>(file: &mut R, start: &[u8]) -> Result<bool, BookError> {
    let damaged = || BookError::Structure("the MOBI has no first record");
    let record = start
        .get(PALM_RECORDS..)
        .and_then(<[u8]>::first_chunk)
        .map(|bytes| u32::from_be_bytes(*bytes))
        .ok_or_else(damaged)?;
    file.seek(SeekFrom::Start(u64::from(record) + MOBI_ENCRYPTION))?;
    let mut kind = [0; 2];
    file.read_exact(&mut kind).map_err(|_| damaged())?;
    Ok(kind != [0, 0])
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    use super::*;

    fn format(bytes: &[u8]) -> Result<Format, BookError> {
        Format::of(Cursor::new(bytes), &Limits::default())
    }

    fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content) in files {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(content).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    fn mobi(encryption: u8) -> Vec<u8> {
        let mut file = vec![0; 200];
        file[PALM_TYPE..PALM_TYPE + 8].copy_from_slice(MOBI);
        file[PALM_RECORDS + 3] = 100;
        file[100 + 13] = encryption;
        file
    }

    #[test]
    fn knows_a_file_by_its_content() {
        assert_eq!(format(&zip(&[(CONTAINER, b"")])).unwrap(), Format::Epub);
        assert_eq!(format(&zip(&[("a/Book.FB2", b"")])).unwrap(), Format::Fb2);
        assert_eq!(
            format(b"\xEF\xBB\xBF<?xml?><FictionBook>").unwrap(),
            Format::Fb2
        );
        let wide: Vec<u8> = "<FictionBook>"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(format(&wide).unwrap(), Format::Fb2);
        assert_eq!(format(b"some bytes %PDF-1.7").unwrap(), Format::Pdf);
        assert_eq!(format(&mobi(0)).unwrap(), Format::Mobi);
        assert_eq!(format(b"nothing").unwrap(), Format::Epub);
        assert_eq!(format(b"").unwrap(), Format::Epub);
    }

    #[test]
    fn says_which_kindle_files_it_cannot_open() {
        assert!(matches!(format(&mobi(2)), Err(BookError::Drm)));
        assert!(matches!(
            format(b"CONT\x02\x00"),
            Err(BookError::ClosedKindle)
        ));
        assert!(matches!(
            format(b"\xEADRMION\xEE"),
            Err(BookError::ClosedKindle)
        ));
        assert!(matches!(
            format(&mobi(0)[..90]),
            Err(BookError::Structure(_))
        ));
    }

    #[test]
    fn gives_the_book_inside_an_archive() {
        let archive = zip(&[("cover.jpg", b"x"), ("book.fb2", b"<FictionBook/>")]);
        let limits = Limits::default();
        let content = Format::Fb2.content(Cursor::new(&archive), &limits).unwrap();
        assert_eq!(content, b"<FictionBook/>");
        assert_eq!(
            Format::Pdf.content(Cursor::new(b"%PDF-"), &limits).unwrap(),
            b"%PDF-"
        );

        let small = Limits {
            converted_bytes: 4,
            ..limits
        };
        for (format, file) in [(Format::Fb2, archive.as_slice()), (Format::Pdf, b"%PDF-")] {
            let result = format.content(Cursor::new(file), &small);
            assert!(matches!(result, Err(BookError::Limit { .. })), "{result:?}");
        }
    }
}
