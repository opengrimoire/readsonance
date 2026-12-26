use std::fs::File;
use std::io::{Error, ErrorKind, Read, Result, Seek, SeekFrom};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use symphonia::core::io::MediaSource;

use crate::storage::storage;

/// The most bytes that the decoder can read for one part of a file. A part stays in memory, and a
/// damaged or hostile file can promise a part as large as the file, such as a picture.
const MOST_AT_ONCE: u64 = 64 << 20;

/// How many bytes the decoder can still read.
#[derive(Clone, Debug)]
pub(super) struct Allowance(Arc<AtomicU64>);

impl Allowance {
    /// Allows one more part.
    pub(super) fn one_part(&self) {
        self.0.store(MOST_AT_ONCE, Ordering::Relaxed);
    }

    /// Allows everything, for a search through the file that keeps nothing.
    pub(super) fn no_limit(&self) {
        self.0.store(u64::MAX, Ordering::Relaxed);
    }
}

/// A file that stops a decoder that reads too much.
pub(super) struct Source {
    file: File,
    bytes: u64,
    allowance: Allowance,
}

impl Source {
    /// Opens a file with an allowance for its first part.
    pub(super) fn open(path: &Path) -> Result<(Self, Allowance)> {
        let file = storage().open(path)?;
        let about = file.metadata()?;
        if !about.is_file() {
            return Err(Error::new(ErrorKind::InvalidInput, "this is not a file"));
        }
        let allowance = Allowance(Arc::new(AtomicU64::new(MOST_AT_ONCE)));
        let source = Self {
            file,
            bytes: about.len(),
            allowance: allowance.clone(),
        };
        Ok((source, allowance))
    }
}

impl Read for Source {
    fn read(&mut self, buffer: &mut [u8]) -> Result<usize> {
        let left = self.allowance.0.load(Ordering::Relaxed);
        if left == 0 {
            return Err(Error::new(ErrorKind::FileTooLarge, "a part is too large"));
        }
        let most = buffer
            .len()
            .min(usize::try_from(left).unwrap_or(usize::MAX));
        let count = self.file.read(&mut buffer[..most])?;
        if left != u64::MAX {
            self.allowance
                .0
                .store(left - count as u64, Ordering::Relaxed);
        }
        Ok(count)
    }
}

impl Seek for Source {
    fn seek(&mut self, to: SeekFrom) -> Result<u64> {
        self.file.seek(to)
    }
}

impl MediaSource for Source {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.bytes)
    }
}
