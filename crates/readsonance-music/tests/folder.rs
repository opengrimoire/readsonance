//! Walks through real folders.

#![allow(clippy::unwrap_used, reason = "a test stops at the first surprise")]

use std::fs::{create_dir_all, remove_dir_all, write};
use std::path::{Path, PathBuf};

use readsonance_music::folder::{FileProblem, path_in, walk};

fn folder(name: &str, files: &[&str]) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = remove_dir_all(&root);
    create_dir_all(&root).unwrap();
    for file in files {
        let path = path_in(&root, file);
        create_dir_all(path.parent().unwrap()).unwrap();
        write(path, "sound").unwrap();
    }
    root
}

#[test]
fn finds_music_in_every_folder_and_nothing_else() {
    let files = [
        "one.MP3",
        "Album/two.flac",
        "Album/Disc 2/三.ogg",
        "Album/old.wma",
        "Album/cover.jpg",
        "Album/.hidden.mp3",
        ".trash/gone.mp3",
        "no extension",
    ];
    let root = folder("walk", &files);
    let found = walk(&root);
    let files: Vec<_> = found
        .files
        .iter()
        .map(|file| (file.path.as_str(), file.problem))
        .collect();
    let expected = [
        ("Album/Disc 2/三.ogg", None),
        ("Album/old.wma", Some(FileProblem::Unsupported)),
        ("Album/two.flac", None),
        ("one.MP3", None),
    ];
    assert_eq!(files, expected);
    assert!(found.files.iter().all(|file| file.bytes == 5));
    assert!(found.files.iter().all(|file| file.modified > 0));
    assert!(found.closed.is_empty() && !found.is_cut);
    assert!(found.covers("one.MP3"));
}

#[test]
fn a_folder_that_is_away_says_nothing_about_its_files() {
    let found = walk(&folder("away", &[]).join("disk"));
    assert!(found.files.is_empty());
    assert_eq!(found.closed, [""]);
    assert!(!found.covers("one.mp3"));
}

#[cfg(unix)]
#[test]
fn links_are_followed_once() {
    use std::os::unix::fs::symlink;

    let root = folder("links", &["Album/one.mp3"]);
    let outside = folder("linked", &["two.mp3"]);
    symlink(&root, root.join("Album/again")).unwrap();
    symlink(&outside, root.join("other")).unwrap();
    symlink(root.join("nothing"), root.join("broken.mp3")).unwrap();
    let paths: Vec<_> = walk(&root)
        .files
        .into_iter()
        .map(|file| file.path)
        .collect();
    assert_eq!(paths, ["Album/one.mp3", "other/two.mp3"]);
}

#[cfg(unix)]
#[test]
fn a_closed_folder_and_a_strange_name_are_reported() {
    use std::ffi::OsStr;
    use std::fs::{Permissions, set_permissions};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::PermissionsExt;

    let root = folder("closed", &["Locked/one.mp3", "Locked too/two.mp3"]);
    write(root.join(OsStr::from_bytes(b"\xff.mp3")), "sound").unwrap();
    let locked = root.join("Locked");
    set_permissions(&locked, Permissions::from_mode(0o000)).unwrap();
    let found = walk(&root);
    set_permissions(&locked, Permissions::from_mode(0o700)).unwrap();
    let problems: Vec<_> = found.files.iter().map(|file| file.problem).collect();
    assert_eq!(problems, [None, Some(FileProblem::Name)]);
    assert_eq!(found.closed, ["Locked"]);
    assert!(!found.covers("Locked/one.mp3"));
    assert!(found.covers("Locked too/two.mp3"));
}
