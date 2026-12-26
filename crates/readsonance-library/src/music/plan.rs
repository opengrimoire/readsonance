//! Compares the music files that the library knows with those that a walk found.

use std::collections::{HashMap, HashSet};

use readsonance_music::folder::{FileProblem, FoundFile, Walk};

/// A file of the last scan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct KnownFile {
    pub id: i64,
    pub folder: i64,
    pub path: String,
    pub bytes: u64,
    pub modified: i64,
    pub missing: bool,
    pub problem: Option<FileProblem>,
}

/// A file that has to be opened. The number is its ID, if the library knows the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ToOpen {
    pub known: Option<i64>,
    pub folder: i64,
    pub file: FoundFile,
}

/// A file with a new place and the same content.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Moved {
    pub id: i64,
    pub folder: i64,
    pub path: String,
}

/// What has to change in the library.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Plan {
    pub open: Vec<ToOpen>,
    pub moved: Vec<Moved>,
    pub back: Vec<i64>,
    pub gone: Vec<i64>,
}

/// Compares every folder at once, so a file can move from one to another.
pub(super) fn compare(known: Vec<KnownFile>, walks: Vec<(i64, Walk)>) -> Plan {
    let mut plan = Plan::default();
    let mut by_place: HashMap<(i64, String), KnownFile> = known
        .into_iter()
        .map(|file| ((file.folder, file.path.clone()), file))
        .collect();
    let mut new = Vec::new();
    let mut coverage = HashMap::new();
    for (folder, mut walk) in walks {
        for file in std::mem::take(&mut walk.files) {
            let Some(known) = by_place.remove(&(folder, file.path.clone())) else {
                new.push((folder, file));
                continue;
            };
            let is_same = known.bytes == file.bytes && known.modified == file.modified;
            // The permission of a file can change without a trace in its size and time.
            if !is_same || known.problem == Some(FileProblem::Unreadable) {
                plan.open.push(ToOpen {
                    known: Some(known.id),
                    folder,
                    file,
                });
            } else if known.missing {
                plan.back.push(known.id);
            }
        }
        coverage.insert(folder, walk);
    }
    // A file that the walk could not look for is not gone. Its place can still be full.
    let absent: Vec<KnownFile> = by_place
        .into_values()
        .filter(|file| {
            coverage
                .get(&file.folder)
                .is_some_and(|walk| walk.covers(&file.path))
        })
        .collect();
    let mut old_places = unique(absent.iter().map(|file| (file.bytes, file.modified, file)));
    let new_places: HashSet<(u64, i64)> = unique(
        new.iter()
            .map(|(_, file)| (file.bytes, file.modified, file)),
    )
    .into_keys()
    .collect();
    let mut moved = HashSet::new();
    for (folder, file) in new {
        let look = (file.bytes, file.modified);
        let old = new_places
            .contains(&look)
            .then(|| old_places.remove(&look))
            .flatten();
        if let Some(old) = old {
            moved.insert(old.id);
            plan.moved.push(Moved {
                id: old.id,
                folder,
                path: file.path,
            });
        } else {
            plan.open.push(ToOpen {
                known: None,
                folder,
                file,
            });
        }
    }
    plan.gone = absent
        .iter()
        .filter(|file| !file.missing && !moved.contains(&file.id))
        .map(|file| file.id)
        .collect();
    plan.gone.sort_unstable();
    plan
}

/// Keeps the files that no other one looks like.
fn unique<File>(files: impl Iterator<Item = (u64, i64, File)>) -> HashMap<(u64, i64), File> {
    let mut found: HashMap<(u64, i64), Option<File>> = HashMap::new();
    for (bytes, modified, file) in files {
        found
            .entry((bytes, modified))
            .and_modify(|file| *file = None)
            .or_insert(Some(file));
    }
    found
        .into_iter()
        .filter_map(|(look, file)| Some((look, file?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(id: i64, path: &str, look: i64) -> KnownFile {
        KnownFile {
            id,
            folder: 1,
            path: path.to_owned(),
            bytes: look.cast_unsigned(),
            modified: look,
            missing: false,
            problem: None,
        }
    }

    fn found(path: &str, look: i64) -> FoundFile {
        FoundFile {
            path: path.to_owned(),
            bytes: look.cast_unsigned(),
            modified: look,
            problem: None,
        }
    }

    fn walk(files: &[(&str, i64)]) -> Walk {
        Walk {
            files: files
                .iter()
                .map(|(path, look)| found(path, *look))
                .collect(),
            ..Walk::default()
        }
    }

    #[test]
    fn opens_only_what_is_new_or_changed() {
        let files = vec![known(1, "a", 10), known(2, "b", 20), known(3, "c", 30)];
        let plan = compare(files, vec![(1, walk(&[("a", 10), ("b", 21), ("d", 40)]))]);
        let opened: Vec<_> = plan
            .open
            .iter()
            .map(|open| (open.known, open.file.path.as_str()))
            .collect();
        assert_eq!(opened, [(Some(2), "b"), (None, "d")]);
        assert_eq!(plan.gone, [3]);
        assert!(plan.moved.is_empty() && plan.back.is_empty());
    }

    #[test]
    fn follows_a_file_to_another_folder() {
        let plan = compare(
            vec![known(1, "a", 10)],
            vec![(1, walk(&[])), (2, walk(&[("x/a", 10)]))],
        );
        let moved = Moved {
            id: 1,
            folder: 2,
            path: "x/a".to_owned(),
        };
        assert_eq!(plan.moved, [moved]);
        assert!(plan.open.is_empty() && plan.gone.is_empty());
    }

    #[test]
    fn does_not_guess_between_equal_files() {
        let two_old = compare(
            vec![known(1, "a", 10), known(2, "b", 10)],
            vec![(1, walk(&[("c", 10)]))],
        );
        assert_eq!(
            (two_old.gone.as_slice(), two_old.open.len()),
            ([1, 2].as_slice(), 1)
        );
        let two_new = compare(
            vec![known(1, "a", 10)],
            vec![(1, walk(&[("c", 10), ("d", 10)]))],
        );
        assert_eq!(
            (two_new.gone.as_slice(), two_new.open.len()),
            ([1].as_slice(), 2)
        );
    }

    #[test]
    fn keeps_the_files_that_it_cannot_look_for() {
        let files = || vec![known(1, "a", 10), known(2, "closed/b", 20)];
        let mut partly = walk(&[]);
        partly.closed.push("closed".to_owned());
        assert_eq!(compare(files(), vec![(1, partly)]).gone, [1]);
        let mut cut = walk(&[]);
        cut.is_cut = true;
        assert!(compare(files(), vec![(1, cut)]).gone.is_empty());
        assert!(compare(files(), vec![]).gone.is_empty());
    }

    #[test]
    fn finds_a_file_that_comes_back() {
        let mut file = known(1, "a", 10);
        file.missing = true;
        let back = compare(vec![file.clone()], vec![(1, walk(&[("a", 10)]))]);
        assert_eq!(back.back, [1]);
        let still_away = compare(vec![file], vec![(1, walk(&[]))]);
        assert_eq!(still_away, Plan::default());
    }

    #[test]
    fn tries_a_forbidden_file_again() {
        let mut file = known(1, "a", 10);
        file.problem = Some(FileProblem::Unreadable);
        assert_eq!(
            compare(vec![file], vec![(1, walk(&[("a", 10)]))])
                .open
                .len(),
            1
        );
    }
}
