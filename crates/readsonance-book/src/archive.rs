use std::collections::HashSet;
use std::io::{Read, Seek};

use zip::ZipArchive;

use crate::error::{BookError, LimitKind};
use crate::limits::Limits;

/// An archive that never gives more than its limits.
pub struct Archive<R> {
    zip: ZipArchive<R>,
    limits: Limits,
    bytes_read: u64,
    files_read: HashSet<usize>,
}

impl<R: Read + Seek> Archive<R> {
    /// Opens an archive and reads only its index.
    ///
    /// # Errors
    ///
    /// Fails when the file is not an archive or has too many files.
    pub fn open(file: R, limits: Limits) -> Result<Self, BookError> {
        let zip = ZipArchive::new(file)?;
        if zip.len() > limits.entries {
            return Err(limit(LimitKind::Entries, "the archive"));
        }
        Ok(Self {
            zip,
            limits,
            bytes_read: 0,
            files_read: HashSet::new(),
        })
    }

    /// The limits of this archive.
    pub fn limits(&self) -> &Limits {
        &self.limits
    }

    /// Whether a file exists.
    pub fn contains(&self, name: &str) -> bool {
        self.zip.index_for_name(name).is_some()
    }

    /// The names of all files, without folders.
    pub fn names(&self) -> Vec<String> {
        self.zip
            .file_names()
            .filter_map(|name| name.ok().map(std::borrow::Cow::into_owned))
            .filter(|name| !name.ends_with('/'))
            .collect()
    }

    /// The size that a file declares. The real size can be different.
    pub fn declared_size(&mut self, name: &str) -> Option<u64> {
        self.zip.by_name(name).ok().map(|entry| entry.size())
    }

    /// Reads one file.
    ///
    /// # Errors
    ///
    /// Fails when the file is missing, damaged or breaks a limit.
    pub fn read(&mut self, name: &str) -> Result<Vec<u8>, BookError> {
        self.read_up_to(name, self.limits.entry_bytes)
    }

    /// Reads one text file as UTF-8, or as UTF-16 when it starts with a byte order mark.
    ///
    /// # Errors
    ///
    /// Fails when the file is missing, damaged or breaks a limit.
    pub fn read_text(&mut self, name: &str) -> Result<String, BookError> {
        let bytes = self.read_up_to(name, self.limits.text_bytes)?;
        Ok(decode(&bytes))
    }

    fn read_up_to(&mut self, name: &str, max_bytes: u64) -> Result<Vec<u8>, BookError> {
        let index = self
            .zip
            .index_for_name(name)
            .ok_or_else(|| BookError::Missing(name.to_owned()))?;
        let entry = self.zip.by_index(index)?;
        let ratio_bytes = entry
            .compressed_size()
            .saturating_mul(self.limits.compression_ratio)
            .max(self.limits.ratio_free_bytes);
        let left = if self.files_read.contains(&index) {
            self.limits.total_bytes
        } else {
            self.limits.total_bytes.saturating_sub(self.bytes_read)
        };
        let (allowed, kind) = [
            (max_bytes, LimitKind::EntryBytes),
            (ratio_bytes, LimitKind::CompressionRatio),
            (left, LimitKind::TotalBytes),
        ]
        .into_iter()
        .min_by_key(|(bytes, _)| *bytes)
        .unwrap_or((0, LimitKind::TotalBytes));

        let mut bytes = Vec::new();
        entry
            .take(allowed.saturating_add(1))
            .read_to_end(&mut bytes)?;
        let size = bytes.len() as u64;
        // A reader asks for the same section many times, so a file counts only once.
        if self.files_read.insert(index) {
            self.bytes_read = self.bytes_read.saturating_add(size);
        }
        if size > allowed {
            return Err(limit(kind, name));
        }
        Ok(bytes)
    }
}

pub(crate) fn limit(kind: LimitKind, file: &str) -> BookError {
    BookError::Limit {
        kind,
        file: file.to_owned(),
    }
}

fn decode(bytes: &[u8]) -> String {
    let utf16 = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
        let units = rest.as_chunks().0.iter().map(|pair| unit(*pair));
        char::decode_utf16(units)
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect()
    };
    match bytes {
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_the_encodings_of_the_standard() {
        assert_eq!(decode("año".as_bytes()), "año");
        assert_eq!(decode(b"\xEF\xBB\xBFa"), "a");
        assert_eq!(decode(b"\xFF\xFEa\0\xF1\0"), "añ");
        assert_eq!(decode(b"\xFE\xFF\0a"), "a");
        assert_eq!(decode(b"a\xFFb"), "a\u{FFFD}b");
    }
}
