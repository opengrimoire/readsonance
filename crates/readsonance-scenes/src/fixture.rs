//! Small books for the tests.

use std::io::{Cursor, Write};

use readsonance_book::{Book, Limits};
use zip::write::{SimpleFileOptions, ZipWriter};

const CONTAINER: &str = r#"<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;

/// A book with one section for each body.
pub(crate) fn book(bodies: &[&str]) -> Book {
    let items: String = (0..bodies.len())
        .map(|index| {
            format!(
                r#"<item id="s{index}" href="{index}.xhtml" media-type="application/xhtml+xml"/>"#
            )
        })
        .collect();
    let spine: String = (0..bodies.len())
        .map(|index| format!(r#"<itemref idref="s{index}"/>"#))
        .collect();
    let package = format!(
        r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata/><manifest>{items}</manifest><spine>{spine}</spine></package>"#
    );
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let mut add = |name: &str, content: &str| {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    };
    add("META-INF/container.xml", CONTAINER);
    add("book.opf", &package);
    for (index, body) in bodies.iter().enumerate() {
        let page =
            format!(r#"<html xmlns="http://www.w3.org/1999/xhtml"><body>{body}</body></html>"#);
        add(&format!("{index}.xhtml"), &page);
    }
    Book::read(zip.finish().unwrap(), Limits::default()).unwrap()
}
