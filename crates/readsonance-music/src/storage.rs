//! Where the music files are. On a computer they are on the disk. On Android the app gets the
//! folders of the person only through the system, so another [`Storage`] answers there.

use std::ffi::OsString;
use std::fs::{File, Metadata};
use std::io::Result;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::UNIX_EPOCH;

/// A file or a folder inside a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Its name.
    pub name: OsString,
    /// What it is.
    pub kind: Kind,
}

/// What an [`Entry`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A folder.
    Folder,
    /// A file.
    File {
        /// Its size.
        bytes: u64,
        /// When it changed, in milliseconds since 1970.
        modified: i64,
    },
    /// Something else, such as a link that leads nowhere.
    Other,
}

/// What is in a folder. An error in it means that the rest is not known.
pub type Entries = Box<dyn Iterator<Item = Result<Entry>>>;

/// Reads folders and opens files. It never changes anything.
pub trait Storage: Send + Sync {
    /// The only path of a folder. Links can give several paths to one folder.
    ///
    /// # Errors
    ///
    /// The app cannot reach the folder.
    fn real_path(&self, folder: &Path) -> Result<PathBuf>;

    /// What is in a folder.
    ///
    /// # Errors
    ///
    /// The app cannot read the folder.
    fn list(&self, folder: &Path) -> Result<Entries>;

    /// Opens a file to read it at any place.
    ///
    /// # Errors
    ///
    /// The app cannot read the file.
    fn open(&self, file: &Path) -> Result<File>;
}

/// The files that the system gives by their path.
struct Disk;

impl Storage for Disk {
    fn real_path(&self, folder: &Path) -> Result<PathBuf> {
        folder.canonicalize()
    }

    fn list(&self, folder: &Path) -> Result<Entries> {
        let entries = std::fs::read_dir(folder)?.map(|entry| {
            let entry = entry?;
            // This follows a link.
            let kind = match std::fs::metadata(entry.path()) {
                Ok(about) if about.is_dir() => Kind::Folder,
                Ok(about) if about.is_file() => Kind::File {
                    bytes: about.len(),
                    modified: modified(&about),
                },
                _ => Kind::Other,
            };
            Ok(Entry {
                name: entry.file_name(),
                kind,
            })
        });
        Ok(Box::new(entries))
    }

    fn open(&self, file: &Path) -> Result<File> {
        File::open(file)
    }
}

fn modified(about: &Metadata) -> i64 {
    about
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .and_then(|time| i64::try_from(time.as_millis()).ok())
        .unwrap_or(0)
}

static STORAGE: OnceLock<Box<dyn Storage>> = OnceLock::new();

/// Sets the storage of the whole app, before it uses any music. Says whether it was the first one.
pub fn set_storage(storage: impl Storage + 'static) -> bool {
    STORAGE.set(Box::new(storage)).is_ok()
}

/// The storage of the app. It is the disk when nobody set another one.
pub fn storage() -> &'static dyn Storage {
    STORAGE.get().map_or(&Disk, |storage| &**storage)
}
