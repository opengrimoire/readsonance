//! Finds the music files of a folder. It never opens a file.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::catalog::{Name, VideoId};
use crate::sound::SoundError;
use crate::storage::{Entry, Kind, Storage, storage};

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
    walk_in(storage(), root)
}

fn walk_in(storage: &dyn Storage, root: &Path) -> Walk {
    let mut found = Walk::default();
    let mut visited = HashSet::new();
    let mut folders = vec![(root.to_owned(), String::new(), 0)];
    while let Some((folder, path, depth)) = folders.pop() {
        // A link can lead back to a folder that contains it.
        let entries = match storage.real_path(&folder).map(|real| visited.insert(real)) {
            Ok(true) => storage.list(&folder),
            Ok(false) => continue,
            Err(error) => Err(error),
        };
        let Ok(entries) = entries else {
            found.closed.push(path);
            continue;
        };
        for entry in entries {
            let Ok(Entry { name, kind }) = entry else {
                found.closed.push(path.clone());
                break;
            };
            let text = name.to_string_lossy();
            if text.starts_with('.') {
                continue;
            }
            let inner = if path.is_empty() {
                text.clone().into_owned()
            } else {
                format!("{path}/{text}")
            };
            match kind {
                Kind::Folder if depth == DEEPEST => found.is_cut = true,
                Kind::Folder => folders.push((folder.join(&name), inner, depth + 1)),
                Kind::File { bytes, modified } => {
                    let Some(problem) = music_problem(&inner) else {
                        continue;
                    };
                    if found.files.len() == MOST_FILES {
                        found.is_cut = true;
                        found.files.sort_by(|one, other| one.path.cmp(&other.path));
                        return found;
                    }
                    found.files.push(FoundFile {
                        path: inner,
                        bytes,
                        modified,
                        problem: if name.to_str().is_none() {
                            Some(FileProblem::Name)
                        } else {
                            problem
                        },
                    });
                }
                Kind::Other => {}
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

/// A title from the name of a file, without its number and without the ID of a video that programs
/// for downloads add.
pub fn title_of(path: &str) -> Option<Name> {
    let name = path.rsplit('/').next()?;
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let without_id = stem
        .strip_suffix(']')
        .and_then(|text| text.rsplit_once(" ["))
        .filter(|(_, id)| VideoId::try_from((*id).to_owned()).is_ok())
        .map_or(stem, |(title, _)| title);
    let rest = without_id.trim_start_matches(|character: char| character.is_ascii_digit());
    let digits = without_id.len() - rest.len();
    let title = rest.trim_start_matches([' ', '.', '-', '_', ')']);
    let separator = &rest[..rest.len() - title.len()];
    // "07 Prologue" and "7. Prologue" start with a number, and "7 seasons" does not.
    let is_clear = digits == 2 || !separator.trim().is_empty();
    let has_number = (1..=3).contains(&digits) && !separator.is_empty() && is_clear;
    let title = if has_number && !title.is_empty() {
        title
    } else {
        without_id
    };
    Name::cleaned(title)
}

/// An album from the folder of a file. A folder for one disc is a part of the album around it.
pub fn album_of(path: &str) -> Option<Name> {
    path.rsplit('/')
        .skip(1)
        .find(|folder| !is_disc(folder))
        .and_then(Name::cleaned)
}

fn is_disc(folder: &str) -> bool {
    let name = folder.to_lowercase();
    ["disc", "disk", "cd", "disco"].iter().any(|word| {
        name.strip_prefix(word).is_some_and(|rest| {
            let number = rest.trim_start_matches([' ', '-', '_', '.']);
            !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
        })
    })
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::io::ErrorKind;

    use super::*;
    use crate::storage::Entries;

    #[test]
    fn a_file_name_gives_a_title() {
        for (path, title) in [
            ("Album/07 Prologue.flac", "Prologue"),
            ("7. Prologue.mp3", "Prologue"),
            ("101 - The road.mp3", "The road"),
            ("1000 words.mp3", "1000 words"),
            ("7 seasons.mp3", "7 seasons"),
            ("12.mp3", "12"),
            ("The sea [dQw4w9_-gXc].webm", "The sea"),
            ("The sea [live].webm", "The sea [live]"),
            ("no extension", "no extension"),
        ] {
            assert_eq!(title_of(path).unwrap().as_str(), title, "{path}");
        }
        assert_eq!(title_of(" .mp3"), None);
    }

    /// A storage with one folder that it can read, inside of the one of the person.
    struct Half;

    impl Storage for Half {
        fn real_path(&self, folder: &Path) -> std::io::Result<PathBuf> {
            Ok(folder.to_owned())
        }

        fn list(&self, folder: &Path) -> std::io::Result<Entries> {
            let kind = |name: &str| match name {
                "song.mp3" => Kind::File {
                    bytes: 3,
                    modified: 7,
                },
                _ => Kind::Folder,
            };
            let names: &[&str] = if folder == Path::new("/card") {
                &["open", "shut"]
            } else if folder == Path::new("/card/open") {
                &["song.mp3"]
            } else {
                return Err(ErrorKind::PermissionDenied.into());
            };
            Ok(Box::new(names.iter().map(move |name| {
                Ok(Entry {
                    name: name.into(),
                    kind: kind(name),
                })
            })))
        }

        fn open(&self, _file: &Path) -> std::io::Result<File> {
            Err(ErrorKind::Unsupported.into())
        }
    }

    #[test]
    fn another_storage_gives_its_files_and_says_what_it_cannot_read() {
        let found = walk_in(&Half, Path::new("/card"));
        assert_eq!(
            found.files,
            [FoundFile {
                path: "open/song.mp3".to_owned(),
                bytes: 3,
                modified: 7,
                problem: None,
            }]
        );
        assert_eq!(found.closed, ["shut"]);
        assert_eq!(walk_in(&Half, Path::new("/away")).closed, [""]);
    }

    #[test]
    fn a_folder_gives_an_album() {
        let album = |path| album_of(path).map(String::from);
        assert_eq!(album("Games/The sea/Disc 2/one.mp3").unwrap(), "The sea");
        assert_eq!(album("CD1/one.mp3"), None);
        assert_eq!(album("Discovery/one.mp3").unwrap(), "Discovery");
        assert_eq!(album("one.mp3"), None);
    }
}
