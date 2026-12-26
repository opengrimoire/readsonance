//! Uses a library on the disk, with small books that are made here.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test stops at the first surprise"
)]

use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use readsonance_book::{BookError, Format, Limits, Locator, Outline, OutlinePage};
use readsonance_library::{
    Added, BookChoice, BookChoices, BookId, BookTheme, Fingerprint, Library, LibraryError,
    Original, Stored, TimeSource, Warning, WarningKind,
};
use readsonance_music::TagCorrection;
use readsonance_music::catalog::TrackId;
use readsonance_music::vocabulary::{Mood, Style};
use zip::write::{SimpleFileOptions, ZipWriter};

const CONTAINER: &str = r#"<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\nnot a real image";

/// A folder that disappears after the test.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let name = format!(
            "readsonance-library-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // Windows can hold a file for a moment. The system cleans its temporary folder anyway.
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// A time that moves only when the test says so.
#[derive(Clone, Default)]
struct ManualTime(Arc<AtomicU64>);

impl TimeSource for ManualTime {
    fn now(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

fn write_book(path: &Path, title: &str, cover: &[u8]) {
    let package = format!(
        r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{title}</dc:title><dc:creator>Ana Example</dc:creator><dc:language>en</dc:language></metadata><manifest><item id="a" href="a.xhtml" media-type="application/xhtml+xml"/><item id="b" href="b.xhtml" media-type="application/xhtml+xml"/><item id="c" href="cover.png" media-type="image/png" properties="cover-image"/></manifest><spine><itemref idref="a"/><itemref idref="b"/></spine></package>"#
    );
    let mut zip = ZipWriter::new(std::fs::File::create(path).unwrap());
    for (name, content) in [
        ("META-INF/container.xml", CONTAINER.as_bytes()),
        ("book.opf", package.as_bytes()),
        (
            "a.xhtml",
            b"<html xmlns=\"http://www.w3.org/1999/xhtml\"><body><p>12345 67890</p></body></html>",
        ),
        (
            "b.xhtml",
            b"<html xmlns=\"http://www.w3.org/1999/xhtml\"><body><p>abcdefghijabcdefghij</p></body></html>",
        ),
        ("cover.png", cover),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap();
}

/// Adds a file that needs no conversion.
async fn add(library: &Library, file: &Path) -> Added {
    library.add(file).await.unwrap().added().unwrap()
}

async fn open(folder: &Folder, time: ManualTime) -> Library {
    Library::open(&folder.0.join("library"), Limits::default(), time)
        .await
        .unwrap()
}

fn place(section: u32, offset: u32) -> Locator {
    Locator {
        section,
        offset,
        context: 7,
    }
}

fn files_in(folder: &Path) -> usize {
    std::fs::read_dir(folder).unwrap().count()
}

#[tokio::test]
async fn keeps_books_and_positions_after_a_restart() {
    let folder = Folder::new();
    let time = ManualTime::default();
    let (first, second) = (folder.0.join("1.epub"), folder.0.join("2.epub"));
    write_book(&first, "First", PNG);
    write_book(&second, "Second", b"<svg onload='x()'/>");

    let library = open(&folder, time.clone()).await;
    let device = library.device().clone();
    let one = add(&library, &first).await;
    let two = add(&library, &second).await;
    assert!(one.new && two.new);
    time.0.store(1_000, Ordering::Relaxed);
    library
        .save_position(&one.book, &place(1, 5))
        .await
        .unwrap();
    library.close().await;

    let library = open(&folder, time).await;
    assert_eq!(library.device(), &device);
    let books = library.books().await.unwrap();
    let titles: Vec<_> = books.iter().map(|book| book.title.as_deref()).collect();
    assert_eq!(
        titles,
        [Some("First"), Some("Second")],
        "the last read is first"
    );
    assert_eq!(books[0].authors, ["Ana Example"]);
    assert_eq!(books[0].progress, Some(0.5));
    assert_eq!(books[1].progress, None);

    let (media_type, image) = library.cover(&one.book).await.unwrap().unwrap();
    assert_eq!((media_type.as_str(), image.as_slice()), ("image/png", PNG));
    assert!(
        !books[1].cover,
        "a cover that is not a plain image is left out"
    );

    let positions = library.positions(&one.book).await.unwrap();
    assert_eq!(positions.len(), 1);
    assert_eq!(positions[0].locator, place(1, 5));
    assert_eq!(positions[0].device, device);
}

#[tokio::test]
async fn gives_the_sections_and_files_of_a_book() {
    let folder = Folder::new();
    let file = folder.0.join("book.epub");
    write_book(&file, "Book", PNG);
    let library = open(&folder, ManualTime::default()).await;
    let added = add(&library, &file).await;

    let sections = library.contents(&added.book).await.unwrap().sections;
    let sections: Vec<_> = sections
        .iter()
        .map(|s| (s.path.as_str(), s.length))
        .collect();
    assert_eq!(sections, [("a.xhtml", 10), ("b.xhtml", 20)]);
    let mut archive = library.archive(&added.book).unwrap();
    assert!(archive.read_text("a.xhtml").unwrap().contains("12345"));
}

#[tokio::test]
async fn removes_a_book_and_can_add_it_again() {
    let folder = Folder::new();
    let file = folder.0.join("book.epub");
    write_book(&file, "Book", PNG);
    let library = open(&folder, ManualTime::default()).await;
    let book = add(&library, &file).await.book;
    library.save_position(&book, &place(0, 3)).await.unwrap();
    assert!(
        !add(&library, &file).await.new,
        "the same file is the same book"
    );

    library.remove(&book).await.unwrap();
    assert!(library.books().await.unwrap().is_empty());
    assert!(library.positions(&book).await.unwrap().is_empty());
    assert!(matches!(
        library.archive(&book),
        Err(LibraryError::UnknownBook)
    ));
    assert_eq!(files_in(&folder.0.join("library/books")), 0);
    assert_eq!(files_in(&folder.0.join("library/covers")), 0);
    assert!(file.exists(), "the file of the person stays");

    assert!(add(&library, &file).await.new);
    let books = library.books().await.unwrap();
    assert_eq!(books.len(), 1);
    assert_eq!(books[0].progress, None);
}

#[tokio::test]
async fn a_bad_file_leaves_nothing_behind() {
    let folder = Folder::new();
    let library = open(&folder, ManualTime::default()).await;
    let file = folder.0.join("book.epub");
    std::fs::write(&file, "this is not a book").unwrap();
    let error = library.add(&file).await.unwrap_err();
    assert!(matches!(error, LibraryError::Book(BookError::Archive(_))));
    assert!(library.books().await.unwrap().is_empty());
    assert_eq!(files_in(&folder.0.join("library/books")), 0);

    let missing = library.add(&folder.0.join("missing.epub")).await;
    assert!(matches!(missing, Err(LibraryError::Io { .. })));
}

#[tokio::test]
async fn a_huge_file_stops_before_it_fills_the_disk() {
    const LIMIT: u64 = 1000;
    let folder = Folder::new();
    let limits = Limits {
        total_bytes: LIMIT,
        ..Limits::default()
    };
    let place = folder.0.join("library");
    let library = Library::open(&place, limits, ManualTime::default());
    let library = library.await.unwrap();
    let file = folder.0.join("book.epub");
    std::fs::write(&file, vec![0; 2 * LIMIT as usize]).unwrap();
    let error = library.add(&file).await.unwrap_err();
    assert!(matches!(error, LibraryError::TooLarge { .. }));
    assert_eq!(files_in(&folder.0.join("library/books")), 0);
}

#[tokio::test]
async fn keeps_the_choices_of_the_device() {
    let folder = Folder::new();
    let library = open(&folder, ManualTime::default()).await;
    assert_eq!(library.preference::<u32>("size").await.unwrap(), None);
    library.set_preference("size", &20_u32).await.unwrap();
    assert_eq!(library.preference::<u32>("size").await.unwrap(), Some(20));
    assert_eq!(library.preference::<Vec<u32>>("size").await.unwrap(), None);
}

#[tokio::test]
async fn keeps_the_choices_about_the_music_of_a_book() {
    let folder = Folder::new();
    let library = open(&folder, ManualTime::default()).await;
    let book = BookId::try_from("a".repeat(64)).unwrap();
    let other = BookId::try_from("b".repeat(64)).unwrap();
    let track = |number: u8| TrackId::try_from(format!("{number:012x}")).unwrap();
    let choose = async |choice| library.choose_for_book(&book, &choice).await.unwrap();
    let keep = |start, end, at, number: Option<u8>| BookChoice::SceneLock {
        start: place(1, start),
        end: place(1, end),
        place: at,
        track: number.map(track),
    };
    assert_eq!(
        library.book_choices(&book).await.unwrap(),
        BookChoices::default()
    );

    choose(BookChoice::Style(Some(Style::Anime))).await;
    choose(BookChoice::Lyrics(true)).await;
    choose(BookChoice::Lock(Some(track(1)))).await;
    choose(keep(0, 100, place(1, 40), Some(2))).await;
    // The top of the page belongs to the scene before.
    choose(keep(200, 300, place(1, 190), Some(3))).await;
    let expected = BookChoices {
        style: Some(Style::Anime),
        lyrics: true,
        lock: Some(track(1)),
        scene_locks: vec![(place(1, 200), track(3)), (place(1, 40), track(2))],
        ..BookChoices::default()
    };
    assert_eq!(library.book_choices(&book).await.unwrap(), expected);
    assert_eq!(
        library.book_choices(&other).await.unwrap(),
        BookChoices::default()
    );

    // The two scenes became one. The new choice takes the place of both.
    choose(keep(0, 300, place(1, 10), Some(4))).await;
    let locks = library.book_choices(&book).await.unwrap().scene_locks;
    assert_eq!(locks, [(place(1, 10), track(4))]);
    choose(keep(0, 300, place(1, 50), None)).await;
    choose(BookChoice::Lock(None)).await;
    choose(BookChoice::Style(None)).await;
    let left = BookChoices {
        lyrics: true,
        ..BookChoices::default()
    };
    assert_eq!(library.book_choices(&book).await.unwrap(), left);
}

#[tokio::test]
async fn keeps_the_tags_of_a_scene_by_part() {
    let folder = Folder::new();
    let library = open(&folder, ManualTime::default()).await;
    let book = BookId::try_from("a".repeat(64)).unwrap();
    let say = async |(start, end), at, correction| {
        let choice = BookChoice::SceneTags {
            start: place(1, start),
            end: place(1, end),
            place: place(1, at),
            correction,
        };
        library.choose_for_book(&book, &choice).await.unwrap();
    };
    let tags = async || library.book_choices(&book).await.unwrap().scene_tags;
    let mood = |value: f32| TagCorrection::Mood(Some(Mood::clamped(value)));
    let nothing = TagCorrection::Settings(Some(BTreeSet::new()));

    say((0, 100), 40, mood(-1.0)).await;
    say((100, 200), 150, mood(0.5)).await;
    // None of the places fits, which is something else than no answer.
    say((0, 100), 40, nothing.clone()).await;
    let expected = [
        (place(1, 40), nothing.clone()),
        (place(1, 150), mood(0.5)),
        (place(1, 40), mood(-1.0)),
    ];
    assert_eq!(tags().await, expected);

    // The two scenes became one. The new mood takes the place of both, and the settings stay.
    say((0, 200), 60, mood(1.0)).await;
    let left = [(place(1, 60), mood(1.0)), (place(1, 40), nothing.clone())];
    assert_eq!(tags().await, left);
    say((0, 200), 90, TagCorrection::Mood(None)).await;
    assert_eq!(tags().await, [(place(1, 40), nothing)]);
    say((0, 200), 90, TagCorrection::Settings(None)).await;
    assert_eq!(tags().await, []);
}

#[tokio::test]
async fn keeps_the_themes_of_the_characters() {
    let folder = Folder::new();
    let library = open(&folder, ManualTime::default()).await;
    let book = BookId::try_from("a".repeat(64)).unwrap();
    let track = |number: u8| TrackId::try_from(format!("{number:012x}")).unwrap();
    let choose = async |at, theme| {
        let place = place(1, at);
        let choice = BookChoice::Theme { place, theme };
        library.choose_for_book(&book, &choice).await.unwrap();
    };
    let choices = async || library.book_choices(&book).await.unwrap();
    let sea = BookTheme::Tracks(vec![track(1), track(2)]);

    choose(10, sea.clone()).await;
    choose(20, BookTheme::Off).await;
    let expected = [(place(1, 20), BookTheme::Off), (place(1, 10), sea.clone())];
    assert_eq!(choices().await.themes, expected);
    // The same choice again is the newest one, because two places can be of one character.
    choose(10, sea.clone()).await;
    let expected = [(place(1, 10), sea.clone()), (place(1, 20), BookTheme::Off)];
    assert_eq!(choices().await.themes, expected);

    // What the app keeps never changes what the person says.
    let heard = [track(3)];
    library
        .keep_theme(&book, &place(1, 10), &heard)
        .await
        .unwrap();
    let choices = choices().await;
    assert_eq!(choices.themes, expected);
    assert_eq!(choices.kept_themes, [(place(1, 10), heard.to_vec())]);
}

#[tokio::test]
async fn separates_every_name_of_a_character_that_was_joined() {
    let folder = Folder::new();
    let library = open(&folder, ManualTime::default()).await;
    let book = BookId::try_from("a".repeat(64)).unwrap();
    let choose = async |choice| library.choose_for_book(&book, &choice).await.unwrap();
    let join = |one, other| BookChoice::Join {
        one: place(1, one),
        other: place(1, other),
    };
    let joins = async || library.book_choices(&book).await.unwrap().joins;

    choose(join(20, 10)).await;
    choose(join(10, 5)).await;
    choose(join(30, 40)).await;
    choose(join(7, 7)).await;
    assert_eq!(joins().await.len(), 3);
    let place = place(1, 5);
    choose(BookChoice::Separate { place }).await;
    let left = joins().await;
    assert_eq!(left.len(), 1);
    assert_eq!((left[0].0.offset, left[0].1.offset), (30, 40));
    choose(join(10, 20)).await;
    assert_eq!(joins().await.len(), 2);
}

#[tokio::test]
async fn keeps_an_analysis_until_its_method_changes() {
    let folder = Folder::new();
    let file = folder.0.join("book.epub");
    write_book(&file, "Book", PNG);
    let library = open(&folder, ManualTime::default()).await;
    let book = add(&library, &file).await.book;

    let old = [(0, vec![9])];
    library.save_impressions(&book, 1, &old).await.unwrap();
    let new = [(2, vec![1, 2]), (0, vec![3])];
    library.save_impressions(&book, 2, &new).await.unwrap();
    assert!(library.impressions(&book, 1).await.unwrap().is_empty());
    assert_eq!(
        library.impressions(&book, 2).await.unwrap(),
        [(0, vec![3]), (2, vec![1, 2])]
    );

    let sheet = || library.cue_sheet::<Vec<u32>>(&book, 2);
    assert_eq!(sheet().await.unwrap(), None);
    library
        .save_cue_sheet(&book, 2, &vec![4_u32, 5])
        .await
        .unwrap();
    assert_eq!(sheet().await.unwrap(), Some(vec![4, 5]));
    assert!(library.impressions(&book, 2).await.unwrap().is_empty());
    let other: Option<Vec<u32>> = library.cue_sheet(&book, 3).await.unwrap();
    assert_eq!(other, None);

    library.remove(&book).await.unwrap();
    assert_eq!(sheet().await.unwrap(), None);
}

#[tokio::test]
async fn books_that_arrive_together_do_not_mix() {
    let folder = Folder::new();
    let library = open(&folder, ManualTime::default()).await;
    let mut tasks = Vec::new();
    for number in 0..6 {
        let path = folder.0.join(format!("{number}.epub"));
        // Two files of each book, so the same book also arrives two times at once.
        write_book(&path, &format!("Book {}", number / 2), PNG);
        let library = library.clone();
        tasks.push(tokio::spawn(async move {
            (number / 2, add(&library, &path).await)
        }));
    }
    let mut new = 0;
    for task in tasks {
        let (number, added) = task.await.unwrap();
        new += usize::from(added.new);
        let title = library.text(&added.book).unwrap().metadata.title;
        assert_eq!(title, Some(format!("Book {number}")));
    }
    assert_eq!(new, 3);
    assert_eq!(library.books().await.unwrap().len(), 3);
    let copies = files_in(&folder.0.join("library/books"));
    assert_eq!(copies, 3, "no copy is left without an end");
}

#[tokio::test]
async fn a_book_that_was_removed_on_another_device_leaves_no_copy() {
    let folders = [Folder::new(), Folder::new()];
    let file = folders[0].0.join("book.epub");
    write_book(&file, "A book", PNG);
    let one = open(&folders[0], ManualTime::default()).await;
    let two = open(&folders[1], ManualTime::default()).await;
    let fingerprint = Fingerprint::try_from("a".repeat(64)).unwrap();
    two.add_peer(one.device(), "One", &fingerprint)
        .await
        .unwrap();
    let book = add(&one, &file).await.book;
    add(&two, &file).await;
    two.save_position(&book, &place(1, 5)).await.unwrap();

    one.remove(&book).await.unwrap();
    let page = one.changes_since(0).await.unwrap();
    two.merge(one.device(), page).await.unwrap();
    assert!(two.books().await.unwrap().is_empty());
    // The reader still shows the book, so its files stay for now.
    assert!(two.delete_removed(Some(&book)).await.unwrap().is_empty());
    assert!(two.text(&book).is_ok());
    assert_eq!(
        two.delete_removed(None).await.unwrap(),
        std::slice::from_ref(&book)
    );
    assert_eq!(files_in(&folders[1].0.join("library/books")), 0);

    add(&two, &file).await;
    assert!(two.positions(&book).await.unwrap().is_empty());
    two.save_position(&book, &place(1, 5)).await.unwrap();
    assert_eq!(two.positions(&book).await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_book_arrives_from_another_device_in_parts() {
    let folders = [Folder::new(), Folder::new()];
    let file = folders[0].0.join("book.epub");
    write_book(&file, "A book", PNG);
    let one = open(&folders[0], ManualTime::default()).await;
    let two = open(&folders[1], ManualTime::default()).await;
    let fingerprint = Fingerprint::try_from("a".repeat(64)).unwrap();
    two.add_peer(one.device(), "One", &fingerprint)
        .await
        .unwrap();
    let revision = one.revision();
    let before = *revision.borrow();
    let book = add(&one, &file).await.book;
    assert!(*revision.borrow() > before);
    let page = one.changes_since(0).await.unwrap();
    two.merge(one.device(), page).await.unwrap();
    let elsewhere = two.books_elsewhere().await.unwrap();
    assert_eq!(elsewhere[0].id, book);
    assert_eq!(elsewhere[0].title.as_deref(), Some("A book"));
    assert!(two.books().await.unwrap().is_empty());

    let (mut source, bytes) = one.book_file(&book).await.unwrap();
    let mut content = Vec::new();
    source.read_to_end(&mut content).unwrap();
    let (mut arriving, start) = two.arriving_file(&book).unwrap();
    assert_eq!((start, bytes), (0, content.len() as u64));
    arriving.write_all(&content[..100]).unwrap();
    drop(arriving);
    two.close().await;
    let two = open(&folders[1], ManualTime::default()).await;
    let (mut arriving, start) = two.arriving_file(&book).unwrap();
    assert_eq!(start, 100);
    arriving.write_all(&content[100..]).unwrap();
    let revision = *two.revision().borrow();
    two.finish_arrival(&book).await.unwrap();
    assert_eq!(two.books().await.unwrap()[0].id, book);
    assert!(two.books_elsewhere().await.unwrap().is_empty());
    // The other device knows all of this already.
    assert_eq!(*two.revision().borrow(), revision);

    let other = BookId::try_from("b".repeat(64)).unwrap();
    let (mut arriving, _) = two.arriving_file(&other).unwrap();
    arriving.write_all(&content).unwrap();
    let wrong = two.finish_arrival(&other).await;
    assert!(matches!(wrong, Err(LibraryError::OtherBook)));
    assert_eq!(files_in(&folders[1].0.join("library/books")), 1);
}

#[tokio::test]
async fn a_book_that_the_person_adds_again_stays() {
    let folders = [Folder::new(), Folder::new()];
    let file = folders[0].0.join("book.epub");
    write_book(&file, "A book", PNG);
    let (early, late) = (ManualTime::default(), ManualTime::default());
    late.0.store(60_000, Ordering::Relaxed);
    let one = open(&folders[0], early).await;
    let two = open(&folders[1], late).await;
    let fingerprint = Fingerprint::try_from("a".repeat(64)).unwrap();
    two.add_peer(one.device(), "One", &fingerprint)
        .await
        .unwrap();
    let book = add(&one, &file).await.book;
    let page = one.changes_since(0).await.unwrap();
    two.merge(one.device(), page).await.unwrap();
    one.remove(&book).await.unwrap();

    // This device does not know about the removal yet.
    add(&two, &file).await;
    let page = one.changes_since(0).await.unwrap();
    two.merge(one.device(), page).await.unwrap();
    assert_eq!(two.books().await.unwrap().len(), 1);
    assert!(two.delete_removed(None).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_removed_book_leaves_no_unfinished_file() {
    let folders = [Folder::new(), Folder::new()];
    let file = folders[0].0.join("book.epub");
    write_book(&file, "A book", PNG);
    let one = open(&folders[0], ManualTime::default()).await;
    let two = open(&folders[1], ManualTime::default()).await;
    let fingerprint = Fingerprint::try_from("a".repeat(64)).unwrap();
    two.add_peer(one.device(), "One", &fingerprint)
        .await
        .unwrap();
    let book = add(&one, &file).await.book;
    let page = one.changes_since(0).await.unwrap();
    two.merge(one.device(), page).await.unwrap();
    let (mut arriving, _) = two.arriving_file(&book).unwrap();
    arriving.write_all(b"a part").unwrap();
    two.delete_removed(None).await.unwrap();
    assert_eq!(files_in(&folders[1].0.join("library/books")), 1);

    one.remove(&book).await.unwrap();
    let page = one.changes_since(0).await.unwrap();
    two.merge(one.device(), page).await.unwrap();
    two.delete_removed(None).await.unwrap();
    assert_eq!(files_in(&folders[1].0.join("library/books")), 0);
}

#[tokio::test]
async fn files_without_a_book_go_at_the_next_start() {
    let folder = Folder::new();
    let file = folder.0.join("book.epub");
    write_book(&file, "A book", PNG);
    let library = open(&folder, ManualTime::default()).await;
    add(&library, &file).await;
    library.close().await;
    let (books, covers) = (
        folder.0.join("library/books"),
        folder.0.join("library/covers"),
    );
    let lost = "b".repeat(64);
    for end in [".epub", ".original", ".arriving"] {
        std::fs::write(books.join(format!("{lost}{end}")), b"lost").unwrap();
    }
    std::fs::write(covers.join(&lost), b"lost").unwrap();

    open(&folder, ManualTime::default()).await;
    // The book stays, and so does the file that can still arrive.
    assert_eq!(files_in(&books), 2);
    assert!(books.join(format!("{lost}.arriving")).exists());
    assert_eq!(files_in(&covers), 1);
}

const FB2: &[u8] = b"<?xml version=\"1.0\"?><FictionBook><body/></FictionBook>";

/// Does the work of a converter: one page with one text.
async fn convert(library: &Library, original: Original, title: Option<&str>) -> Added {
    let mut conversion = library.convert(original).unwrap();
    let page =
        "<html xmlns=\"http://www.w3.org/1999/xhtml\"><body><p>12345 67890</p></body></html>";
    conversion.add("page-1.xhtml", page.as_bytes()).unwrap();
    let outline = Outline {
        title: title.map(str::to_owned),
        pages: vec![OutlinePage {
            name: "page-1.xhtml".to_owned(),
            aside: false,
        }],
        ..Outline::default()
    };
    let warnings = vec![Warning {
        kind: WarningKind::LostPictures,
        count: 2,
    }];
    library
        .finish_conversion(conversion, outline, 1, warnings)
        .await
        .unwrap()
}

fn original(stored: Stored) -> Original {
    match stored {
        Stored::Original(original) => original,
        Stored::Added(added) => panic!("{added:?} needed no conversion"),
    }
}

#[tokio::test]
async fn a_file_of_another_format_becomes_a_book_after_its_conversion() {
    let folder = Folder::new();
    let library = open(&folder, ManualTime::default()).await;
    let copies = folder.0.join("library/books");
    let file = folder.0.join("The name.fb2");
    std::fs::write(&file, FB2).unwrap();

    let waiting = original(library.add(&file).await.unwrap());
    assert_eq!(waiting.format, Format::Fb2);
    assert_eq!(library.original_content(&waiting).await.unwrap(), FB2);
    assert!(library.books().await.unwrap().is_empty());
    drop(library.convert(waiting).unwrap());
    assert_eq!(files_in(&copies), 0, "a stopped conversion leaves nothing");

    let waiting = original(library.add(&file).await.unwrap());
    let added = convert(&library, waiting, None).await;
    assert!(added.new);
    let books = library.books().await.unwrap();
    assert_eq!(books[0].title.as_deref(), Some("The name"));
    assert_eq!(books[0].format, Format::Fb2);
    assert_eq!(books[0].warnings[0].count, 2);
    assert_eq!(library.text(&added.book).unwrap().sections[0].length(), 10);

    assert_eq!(library.original_of(&added.book).await.unwrap(), FB2);
    let (mut file_of_book, bytes) = library.book_file(&added.book).await.unwrap();
    let mut content = Vec::new();
    file_of_book.read_to_end(&mut content).unwrap();
    assert_eq!((content.as_slice(), bytes), (FB2, FB2.len() as u64));

    let again = library.add(&file).await.unwrap().added();
    assert!(again.is_some_and(|again| !again.new && again.book == added.book));
    assert_eq!(files_in(&copies), 2);
    library.remove(&added.book).await.unwrap();
    assert_eq!(files_in(&copies), 0);
}

#[tokio::test]
async fn a_file_of_another_format_is_converted_again_on_the_next_device() {
    let folders = [Folder::new(), Folder::new()];
    let one = open(&folders[0], ManualTime::default()).await;
    let two = open(&folders[1], ManualTime::default()).await;
    let fingerprint = Fingerprint::try_from("a".repeat(64)).unwrap();
    two.add_peer(one.device(), "One", &fingerprint)
        .await
        .unwrap();
    let file = folders[0].0.join("file.fb2");
    std::fs::write(&file, FB2).unwrap();
    let waiting = original(one.add(&file).await.unwrap());
    let book = convert(&one, waiting, Some("A title")).await.book;
    let page = one.changes_since(0).await.unwrap();
    two.merge(one.device(), page).await.unwrap();

    let (mut arriving, _) = two.arriving_file(&book).unwrap();
    arriving.write_all(FB2).unwrap();
    let revision = *two.revision().borrow();
    let waiting = original(two.finish_arrival(&book).await.unwrap());
    assert_eq!(waiting.name, "A title");
    assert_eq!(two.books_elsewhere().await.unwrap().len(), 1);
    drop(two.convert(waiting).unwrap());
    // After a conversion that stopped, the file does not have to arrive again.
    let (_, here) = two.arriving_file(&book).unwrap();
    assert_eq!(here, FB2.len() as u64);
    let waiting = original(two.finish_arrival(&book).await.unwrap());
    assert_eq!(convert(&two, waiting, None).await.book, book);
    two.forget_arrival(&book).unwrap();
    two.forget_arrival(&book).unwrap();
    assert_eq!(files_in(&folders[1].0.join("library/books")), 2);
    assert_eq!(
        two.books().await.unwrap()[0].title.as_deref(),
        Some("A title")
    );
    assert!(two.books_elsewhere().await.unwrap().is_empty());
    // The other device knows all of this already.
    assert_eq!(*two.revision().borrow(), revision);
}
