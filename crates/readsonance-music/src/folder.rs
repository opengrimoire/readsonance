//! Finds the music files of a folder. It only reads, and it never opens a file.

use std::collections::HashSet;
use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use crate::sound::SoundError;

/// The most files in one folder of a person.
const MOST_FILES: usize = 200_000;
/// The most folders inside each other.
const DEEPEST: usize = 32;
/// The formats that the app opens. The inside of the file decides what it is.
const MUSIC: [&str; 18] = [
    "aac", "aif", "aiff", "alac", "flac", "m4a", "m4b", "mka", "mkv", "mp3", "mp4", "oga", "ogg",
    "opus", "wav", "wave", "webm", "weba",
];
/// Formats of music without a decoder in the app. The person sees them in the list of problems.
const OTHER_MUSIC: [&str; 14] = [
    "ac3", "amr", "ape", "dff", "dsf", "dts", "mid", "midi", "mpc", "ra", "tak", "tta", "wma", "wv",
];

/// Why the app cannot use a music file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FileProblem {
    /// The app has no decoder for the format.
    Unsupported,
    /// The file is damaged, or it is not a music file.
    Damaged,
    /// The file has no sound.
    Empty,
    /// The file is too long or too strange.
    Limit,
    /// The system does not let the app read the file.
    Unreadable,
    /// The name of the file is not valid text.
    Name,
}

impl From<&SoundError> for FileProblem {
    fn from(error: &SoundError) -> Self {
        match error {
            SoundError::Io(_) => Self::Unreadable,
            SoundError::Unsupported(_) => Self::Unsupported,
            SoundError::Damaged(_) | SoundError::Panicked => Self::Damaged,
            SoundError::Empty => Self::Empty,
            SoundError::Limit(_) => Self::Limit,
        }
    }
}

/// A music file in a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundFile {
    /// The path from the folder of the person, with `/` between the names on every system.
    pub path: String,
    /// Its size.
    pub bytes: u64,
    /// When it changed, in milliseconds since 1970.
    pub modified: i64,
    /// Why the app does not have to open it.
    pub problem: Option<FileProblem>,
}

/// The result of a walk through a folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Walk {
    /// The music files, by path.
    pub files: Vec<FoundFile>,
    /// Folders that the system did not let the app read. The one of the person is an empty path.
    pub closed: Vec<String>,
    /// Whether the walk stopped at a limit, so some files are not in the list.
    pub is_cut: bool,
}

impl Walk {
    /// Whether the walk can say that a file is not there any more.
    pub fn covers(&self, path: &str) -> bool {
        !self.is_cut
            && !self.closed.iter().any(|closed| {
                closed.is_empty()
                    || path
                        .strip_prefix(closed.as_str())
                        .is_some_and(|rest| rest.starts_with('/'))
            })
    }
}

/// The path of a file on this system.
pub fn path_in(root: &Path, path: &str) -> PathBuf {
    let mut whole = root.to_owned();
    whole.extend(path.split('/'));
    whole
}

/// Finds the music files of a folder and of the folders inside it. Hidden ones are left out.
pub fn walk(root: &Path) -> Walk {
    let mut found = Walk::default();
    let mut visited = HashSet::new();
    let mut folders = vec![(root.to_owned(), String::new(), 0)];
    while let Some((folder, path, depth)) = folders.pop() {
        // A link can lead back to a folder that contains it.
        let new = folder
            .canonicalize()
            .map(|canonical| visited.insert(canonical));
        let entries = match new {
            Ok(true) => std::fs::read_dir(&folder),
            Ok(false) => continue,
            Err(error) => Err(error),
        };
        let Ok(entries) = entries else {
            found.closed.push(path);
            continue;
        };
        for entry in entries {
            let Ok(entry) = entry else {
                found.closed.push(path.clone());
                break;
            };
            let name = entry.file_name();
            let text = name.to_string_lossy();
            if text.starts_with('.') {
                continue;
            }
            let inner = if path.is_empty() {
                text.clone().into_owned()
            } else {
                format!("{path}/{text}")
            };
            // This follows a link, and a link that leads nowhere is not a file.
            let Ok(about) = std::fs::metadata(entry.path()) else {
                continue;
            };
            if about.is_dir() {
                if depth == DEEPEST {
                    found.is_cut = true;
                } else {
                    folders.push((entry.path(), inner, depth + 1));
                }
            } else if about.is_file()
                && let Some(problem) = music_problem(&inner)
            {
                if found.files.len() == MOST_FILES {
                    found.is_cut = true;
                    found.files.sort_by(|one, other| one.path.cmp(&other.path));
                    return found;
                }
                found.files.push(FoundFile {
                    path: inner,
                    bytes: about.len(),
                    modified: modified(&about),
                    problem: if name.to_str().is_none() {
                        Some(FileProblem::Name)
                    } else {
                        problem
                    },
                });
            }
        }
    }
    found.files.sort_by(|one, other| one.path.cmp(&other.path));
    found
}

/// Nothing for a file that is not music, and else the problem of its format, if it has one.
#[allow(
    clippy::option_option,
    reason = "the two levels answer two questions of one caller"
)]
fn music_problem(path: &str) -> Option<Option<FileProblem>> {
    let extension = Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
    if MUSIC.contains(&extension.as_str()) {
        Some(None)
    } else {
        OTHER_MUSIC
            .contains(&extension.as_str())
            .then_some(Some(FileProblem::Unsupported))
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
