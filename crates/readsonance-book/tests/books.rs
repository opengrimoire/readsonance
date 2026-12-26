//! Reads small books that are made here: good, damaged and hostile ones.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test stops at the first surprise"
)]

use std::io::{Cursor, Write};

use readsonance_book::{Archive, Book, BookError, LimitKind, Limits, Locator, ParagraphKind};
use zip::write::{SimpleFileOptions, ZipWriter};

const CONTAINER: &str = r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;

const PACKAGE: &str = r#"<?xml version="1.0"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>  A small
      book </dc:title><dc:creator>Ana Example</dc:creator><dc:creator>Leo Example</dc:creator>
    <dc:language>en</dc:language>
  </metadata>
  <manifest>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="one" href="text/one.xhtml" media-type="application/xhtml+xml"/>
    <item id="two" href="text/t%20wo.xhtml" media-type="application/xhtml+xml"/>
    <item id="gone" href="text/gone.xhtml" media-type="application/xhtml+xml"/>
    <item id="cover" href="cover.jpg" media-type="image/jpeg" properties="cover-image"/>
    <item id="out" href="../../../etc/passwd" media-type="application/xhtml+xml"/>
  </manifest>
  <spine><itemref idref="one"/><itemref idref="gone"/><itemref idref="two"/><itemref idref="nothing"/></spine>
</package>"#;

const NAVIGATION: &str = r##"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><body>
<nav epub:type="toc"><ol><li><a href="text/one.xhtml">One</a><ol><li><a href="text/one.xhtml#b">Part b</a></li></ol></li><li><a href="text/t%20wo.xhtml">Two</a></li><li><a href="https://example.com/">Web</a></li></ol></nav></body></html>"##;

const ONE: &str = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>One</title></head><body>
<h1>Chapter one</h1><p>The rain fell on the old roof all night long.</p>
<hr/><p id="b">In the morning, a letter was waiting at the door.</p></body></html>"#;

const TWO: &str = r#"<html xmlns="http://www.w3.org/1999/xhtml"><body><h1>Chapter two</h1><p>She read it twice and then she burned it in silence.</p></body></html>"#;

fn archive(files: &[(&str, &str)]) -> Cursor<Vec<u8>> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in files {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
    zip.finish().unwrap()
}

/// The good book, with some files replaced or added.
fn book_with(changes: &[(&str, &str)]) -> Cursor<Vec<u8>> {
    let mut files = vec![
        ("mimetype", "application/epub+zip"),
        ("META-INF/container.xml", CONTAINER),
        ("OEBPS/content.opf", PACKAGE),
        ("OEBPS/nav.xhtml", NAVIGATION),
        ("OEBPS/text/one.xhtml", ONE),
        ("OEBPS/text/t wo.xhtml", TWO),
    ];
    for (name, content) in changes {
        files.retain(|(known, _)| known != name);
        files.push((name, content));
    }
    archive(&files)
}

fn read(file: Cursor<Vec<u8>>) -> Result<Book, BookError> {
    Book::read(file, Limits::default())
}

#[test]
fn reads_metadata_sections_and_chapters() {
    let book = read(book_with(&[])).unwrap();
    assert_eq!(book.metadata.title.as_deref(), Some("A small book"));
    assert_eq!(book.metadata.authors, ["Ana Example", "Leo Example"]);
    assert_eq!(book.metadata.language.as_deref(), Some("en"));
    assert_eq!(book.metadata.cover.as_deref(), Some("OEBPS/cover.jpg"));

    let kinds: Vec<_> = book.sections[0].paragraphs.iter().map(|p| p.kind).collect();
    assert_eq!(
        kinds,
        [
            ParagraphKind::Heading(1),
            ParagraphKind::Text,
            ParagraphKind::Break,
            ParagraphKind::Text,
        ]
    );
    // The missing file keeps its place, so that the indexes match the reader.
    assert_eq!(book.sections.len(), 3);
    assert!(book.sections[1].paragraphs.is_empty());

    let chapters: Vec<_> = book
        .chapters()
        .into_iter()
        .map(|c| (c.start.section, c.start.offset, c.depth, c.title))
        .collect();
    let part_b = book.sections[0].paragraphs[3].start;
    assert_eq!(
        chapters,
        [
            (0, 0, 0, "One".to_owned()),
            (0, part_b, 1, "Part b".to_owned()),
            (2, 0, 0, "Two".to_owned())
        ]
    );
}

#[test]
fn a_locator_survives_a_changed_file() {
    let before = read(book_with(&[])).unwrap();
    let letter = before.sections[0].paragraphs[3].start;
    let place = before.locator(0, letter).unwrap();
    assert_eq!(before.resolve(place), Some(place));

    let longer = ONE.replace("The rain", "That year, the cold rain");
    let after = read(book_with(&[("OEBPS/text/one.xhtml", &longer)])).unwrap();
    let found = after.resolve(place).unwrap();
    assert_eq!(found.offset, after.sections[0].paragraphs[3].start);

    let moved = [
        ("OEBPS/text/one.xhtml", TWO),
        ("OEBPS/text/t wo.xhtml", ONE),
    ];
    let found = read(book_with(&moved)).unwrap().resolve(place).unwrap();
    assert_eq!((found.section, found.offset), (2, letter));
}

#[test]
fn a_locator_of_lost_text_gives_a_valid_place() {
    let book = read(book_with(&[])).unwrap();
    let lost = Locator {
        section: 900,
        offset: 1_000_000,
        context: 1,
    };
    let place = book.resolve(lost).unwrap();
    assert_eq!(
        (place.section, place.offset),
        (2, book.sections[2].length())
    );
}

#[test]
fn rejects_files_that_are_not_books() {
    for bytes in [&b""[..], b"PK\x03\x04", b"hello, this is not an archive"] {
        assert!(read(Cursor::new(bytes.to_vec())).is_err());
    }
    assert!(matches!(
        read(archive(&[("a.txt", "a")])),
        Err(BookError::Missing(_))
    ));
    for container in ["", "<container/>", "<container>", "not xml"] {
        assert!(matches!(
            read(book_with(&[("META-INF/container.xml", container)])),
            Err(BookError::Structure(_))
        ));
    }
    let outside = CONTAINER.replace("OEBPS/content.opf", "../../content.opf");
    assert!(matches!(
        read(book_with(&[("META-INF/container.xml", &outside)])),
        Err(BookError::Path(_))
    ));
}

#[test]
fn a_cut_or_changed_archive_never_panics() {
    let good = book_with(&[]).into_inner();
    for end in (0..good.len()).step_by(37) {
        let _ = read(Cursor::new(good[..end].to_vec()));
    }
    for index in (0..good.len()).step_by(11) {
        let mut bad = good.clone();
        bad[index] ^= 0xFF;
        let _ = read(Cursor::new(bad));
    }
}

#[test]
fn a_broken_table_of_contents_does_not_stop_the_reading() {
    let package = PACKAGE.replace(r#" properties="nav""#, "").replace(
        "application/xhtml+xml\"/>\n    <item id=\"one\"",
        "application/x-dtbncx+xml\"/>\n    <item id=\"one\"",
    );
    let book = read(book_with(&[
        ("OEBPS/content.opf", &package),
        ("OEBPS/nav.xhtml", "<ncx><navMap>"),
    ]))
    .unwrap();
    assert!(book.chapters().is_empty());
    assert_eq!(book.sections.len(), 3);
}

#[test]
fn recognizes_drm_but_not_hidden_fonts() {
    let encryption = |algorithm: &str| {
        format!(
            r#"<encryption xmlns="urn:oasis:names:tc:opendocument:xmlns:container" xmlns:enc="http://www.w3.org/2001/04/xmlenc#"><enc:EncryptedData><enc:EncryptionMethod Algorithm="{algorithm}"/></enc:EncryptedData></encryption>"#
        )
    };
    let fonts = encryption("http://www.idpf.org/2008/embedding");
    assert!(read(book_with(&[("META-INF/encryption.xml", &fonts)])).is_ok());
    let text = encryption("http://www.w3.org/2001/04/xmlenc#aes128-cbc");
    for change in [
        ("META-INF/encryption.xml", text.as_str()),
        ("META-INF/rights.xml", "<rights/>"),
        ("META-INF/license.lcpl", "{}"),
    ] {
        assert!(matches!(read(book_with(&[change])), Err(BookError::Drm)));
    }
}

#[test]
fn limits_stop_archives_that_ask_for_too_much() {
    let spaces = " ".repeat(4 * 1024 * 1024);
    let bomb = format!("<html><body><p>{spaces}</p></body></html>");
    let result = read(book_with(&[("OEBPS/text/one.xhtml", &bomb)]));
    assert_limit(result, LimitKind::CompressionRatio);

    let small = |change: fn(&mut Limits)| {
        let mut limits = Limits::default();
        change(&mut limits);
        Book::read(book_with(&[]), limits)
    };
    assert_limit(small(|limits| limits.entries = 3), LimitKind::Entries);
    assert_limit(
        small(|limits| limits.text_bytes = 300),
        LimitKind::EntryBytes,
    );
    assert_limit(
        small(|limits| limits.total_bytes = 1500),
        LimitKind::TotalBytes,
    );
    assert_limit(small(|limits| limits.sections = 2), LimitKind::Sections);
    assert_limit(small(|limits| limits.nodes = 10), LimitKind::Nodes);
    assert_limit(small(|limits| limits.depth = 3), LimitKind::Depth);
}

fn assert_limit(result: Result<Book, BookError>, expected: LimitKind) {
    match result {
        Err(BookError::Limit { kind, .. }) => assert_eq!(kind, expected),
        other => panic!("expected {expected:?}, got {:?}", other.map(|_| "a book")),
    }
}

#[test]
fn a_file_that_is_read_again_counts_once() {
    let limits = Limits {
        total_bytes: 200,
        ..Limits::default()
    };
    let text = "a".repeat(150);
    let mut archive =
        Archive::open(archive(&[("one.txt", &text), ("two.txt", &text)]), limits).unwrap();
    for _ in 0..5 {
        assert_eq!(archive.read_text("one.txt").unwrap(), text);
    }
    assert!(matches!(
        archive.read_text("two.txt"),
        Err(BookError::Limit {
            kind: LimitKind::TotalBytes,
            ..
        })
    ));
}

#[test]
fn a_path_outside_the_archive_reaches_no_file() {
    let mut archive = Archive::open(book_with(&[]), Limits::default()).unwrap();
    for path in [
        "../../../../etc/passwd",
        "/etc/passwd",
        "OEBPS/../../etc/passwd",
    ] {
        assert!(
            matches!(archive.read(path), Err(BookError::Missing(_))),
            "{path}"
        );
    }
    let outside = r#"<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="../../../../etc/passwd" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
    assert!(read(book_with(&[("META-INF/container.xml", outside)])).is_err());
}

#[test]
fn repeated_sections_count_every_time() {
    let spine = |count: usize| {
        PACKAGE.replace(
            r#"<itemref idref="gone"/>"#,
            &r#"<itemref idref="two"/>"#.repeat(count),
        )
    };
    let book = read(book_with(&[("OEBPS/content.opf", &spine(3))])).unwrap();
    assert_eq!(book.sections.len(), 5);
    assert_eq!(book.sections[1].paragraphs, book.sections[4].paragraphs);

    let words = format!(
        "<html><body><p>{}</p></body></html>",
        "word ".repeat(200_000)
    );
    let files = [
        ("OEBPS/content.opf", spine(5_000)),
        ("OEBPS/text/t wo.xhtml", words),
    ];
    let files = files.each_ref().map(|(name, text)| (*name, text.as_str()));
    assert_limit(read(book_with(&files)), LimitKind::Text);
}

#[test]
fn names_and_contents_have_a_limit() {
    let long = "name ".repeat(50_000);
    let creators = "<dc:creator>Ana Example</dc:creator>".repeat(5_000);
    let package = PACKAGE
        .replace("A small", &long)
        .replace("<dc:creator>Ana Example</dc:creator>", &creators);
    let entries = r#"<li><a href="text/one.xhtml#b">x</a></li>"#.repeat(100_000);
    let navigation = NAVIGATION.replace("<li><a href=\"text/one.xhtml\">One</a>", &entries);
    let book = read(book_with(&[
        ("OEBPS/content.opf", &package),
        ("OEBPS/nav.xhtml", &navigation),
    ]))
    .unwrap();
    assert_eq!(book.contents().len(), Limits::default().contents);
    assert!(book.metadata.title.unwrap().len() <= 1000);
    assert_eq!(book.metadata.authors.len(), 100);
}

#[test]
fn gives_the_first_words_between_two_places() {
    let book = read(book_with(&[])).unwrap();
    let place = |section, text: &str| {
        book.search(text, 1)
            .iter()
            .map(|f| f.start)
            .find(|p| p.section == section)
            .unwrap()
    };
    let start = book.locator(0, 0).unwrap();
    let (morning, door) = (place(0, "In the"), place(0, "door"));
    let last = book
        .locator(9, 0)
        .or_else(|| book.locator(2, u32::MAX))
        .unwrap();

    // The title is not part of the story, and a word is never cut.
    assert_eq!(book.first_words(start, last, 20), "The rain fell on the");
    assert_eq!(book.first_words(start, last, 19), "The rain fell on");
    // It ends with the scene, and goes on in the next section.
    assert_eq!(
        book.first_words(morning, door, 90),
        "In the morning, a letter was waiting at the"
    );
    assert_eq!(book.first_words(door, last, 20), "door. She read it");
    // It can start inside a paragraph.
    let letter = place(0, "letter");
    assert_eq!(book.first_words(letter, last, 10), "letter was");
    // Some writings have no spaces.
    assert_eq!(book.first_words(letter, last, 3), "let");
    assert_eq!(book.first_words(last, start, 90), "");
}
