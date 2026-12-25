//! Small books and a folder for the tests.

use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use readsonance_book::{Book, Limits};
use readsonance_scenes::Impression;
use zip::write::{SimpleFileOptions, ZipWriter};

const CONTAINER: &str = r#"<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
/// Length of a vector of the text model.
const VECTOR: usize = 384;

/// An impression without anything special.
pub(crate) fn calm() -> Impression {
    Impression::from_vector(&[0.0; VECTOR])
}

/// An EPUB where each section has some passages of 100 words and 400 counted characters.
pub(crate) fn epub(sections: usize, passages: usize) -> Vec<u8> {
    let items: String = (0..sections)
        .map(|index| {
            format!(
                r#"<item id="s{index}" href="{index}.xhtml" media-type="application/xhtml+xml"/>"#
            )
        })
        .collect();
    let spine: String = (0..sections)
        .map(|index| format!(r#"<itemref idref="s{index}"/>"#))
        .collect();
    let package = format!(
        r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata/><manifest>{items}</manifest><spine>{spine}</spine></package>"#
    );
    let paragraph = format!("<p>{}</p>", "word ".repeat(100));
    let page = format!(
        r#"<html xmlns="http://www.w3.org/1999/xhtml"><body>{}</body></html>"#,
        paragraph.repeat(passages)
    );
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let mut add = |name: &str, content: &str| {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    };
    add("META-INF/container.xml", CONTAINER);
    add("book.opf", &package);
    for index in 0..sections {
        add(&format!("{index}.xhtml"), &page);
    }
    zip.finish().unwrap().into_inner()
}

/// The text of such a book.
pub(crate) fn text_of(sections: usize, passages: usize) -> Book {
    Book::read(Cursor::new(epub(sections, passages)), Limits::default()).unwrap()
}

/// A folder that disappears after the test.
pub(crate) struct Folder(PathBuf);

impl Folder {
    pub(crate) fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let name = format!(
            "readsonance-analysis-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // Windows can hold a file for a moment. The system cleans its temporary folder anyway.
        std::fs::remove_dir_all(&self.0).ok();
    }
}
