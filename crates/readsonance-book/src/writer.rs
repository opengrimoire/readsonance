//! Writes the EPUB that a converter makes from another format.
//!
//! The converter gives pages and pictures with simple names, and an [`Outline`]. The files that
//! describe the book are written here, so a hostile original has no way to them. Two devices write
//! the same bytes from the same parts.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::io::{Seek, Write};

use quick_xml::escape::escape;
use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::archive::limit;
use crate::error::{BookError, LimitKind};
use crate::limits::Limits;

const FOLDER: &str = "book/";
const PACKAGE: &str = "book/package.opf";
const NAV: &str = "book/nav.xhtml";
const MEDIA_TYPE: &str = "application/epub+zip";
const CONTAINER: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="book/package.opf" media-type="application/oebps-package+xml"/></rootfiles></container>
"#;
/// The standard wants a time. A real one would make the same book different on each device.
const MODIFIED: &str = "2000-01-01T00:00:00Z";
/// Longest name of a part, in bytes.
const MAX_NAME: usize = 80;
/// The kinds of parts, by the end of their names.
const KINDS: [(&str, &str); 11] = [
    ("xhtml", "application/xhtml+xml"),
    ("css", "text/css"),
    ("jpg", "image/jpeg"),
    ("png", "image/png"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("svg", "image/svg+xml"),
    ("ttf", "font/ttf"),
    ("otf", "font/otf"),
    ("woff", "font/woff"),
    ("woff2", "font/woff2"),
];

/// A document in the reading order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutlinePage {
    /// The name of its part.
    pub name: String,
    /// Whether it is outside the normal reading, such as notes.
    pub aside: bool,
}

/// An entry of the table of contents.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutlineEntry {
    /// The title.
    pub title: String,
    /// How deep it is, from 0.
    pub depth: u8,
    /// The name of a page, with or without `#` and an ID.
    pub target: String,
}

/// What a converter says about the whole book.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Outline {
    /// The title, when the original has one.
    pub title: Option<String>,
    /// The authors.
    pub authors: Vec<String>,
    /// The language tag, when the original has one.
    pub language: Option<String>,
    /// The name of the picture of the cover.
    pub cover: Option<String>,
    /// The documents in the reading order.
    pub pages: Vec<OutlinePage>,
    /// The table of contents.
    pub contents: Vec<OutlineEntry>,
}

/// An EPUB that is not complete yet.
pub struct EpubWriter<W: Write + Seek> {
    zip: ZipWriter<W>,
    limits: Limits,
    names: Vec<(String, &'static str)>,
    known: HashSet<String>,
    bytes: u64,
}

impl<W: Write + Seek> EpubWriter<W> {
    /// Starts a book.
    ///
    /// # Errors
    ///
    /// The file cannot be written.
    pub fn new(file: W, limits: Limits) -> Result<Self, BookError> {
        let mut writer = Self {
            zip: ZipWriter::new(file),
            limits,
            names: Vec::new(),
            known: HashSet::new(),
            bytes: 0,
        };
        writer.write("mimetype", MEDIA_TYPE.as_bytes(), false)?;
        writer.write("META-INF/container.xml", CONTAINER.as_bytes(), true)?;
        Ok(writer)
    }

    /// Adds a page, a style, a picture or a font.
    ///
    /// # Errors
    ///
    /// The name is not a simple one or is there already, the book breaks a limit, or the file
    /// cannot be written.
    pub fn add(&mut self, name: &str, content: &[u8]) -> Result<(), BookError> {
        let media_type = media_type(name).ok_or_else(|| wrong_name(name))?;
        if !self.known.insert(name.to_owned()) {
            return Err(wrong_name(name));
        }
        let is_text = matches!(media_type, "application/xhtml+xml" | "text/css");
        let most = if is_text {
            self.limits.text_bytes
        } else {
            self.limits.entry_bytes
        };
        let bytes = content.len() as u64;
        if bytes > most {
            return Err(limit(LimitKind::EntryBytes, name));
        }
        if self.names.len() >= self.limits.entries {
            return Err(limit(LimitKind::Entries, name));
        }
        self.bytes = self.bytes.saturating_add(bytes);
        if self.bytes > self.limits.total_bytes {
            return Err(limit(LimitKind::TotalBytes, name));
        }
        // Pictures are compressed already, except drawings.
        let is_compact = media_type.starts_with("image/") && media_type != "image/svg+xml";
        self.write(&format!("{FOLDER}{name}"), content, !is_compact)?;
        self.names.push((name.to_owned(), media_type));
        Ok(())
    }

    /// Writes the files that describe the book, and gives back the file.
    ///
    /// `identifier` names the original, and `title` is for a book without a title.
    ///
    /// # Errors
    ///
    /// The outline names a part that does not exist or has no pages, or the file cannot be written.
    pub fn finish(
        mut self,
        outline: &Outline,
        identifier: &str,
        title: &str,
    ) -> Result<W, BookError> {
        if outline.pages.is_empty() {
            return Err(BookError::Structure("the book has no pages"));
        }
        for (count, most, kind) in [
            (
                outline.pages.len(),
                self.limits.sections,
                LimitKind::Sections,
            ),
            (
                outline.contents.len(),
                self.limits.contents,
                LimitKind::Entries,
            ),
        ] {
            if count > most {
                return Err(limit(kind, PACKAGE));
            }
        }
        let used = outline.pages.iter().map(|page| page.name.as_str());
        let targets = outline.contents.iter().map(|entry| page_of(&entry.target));
        for name in used.chain(targets).chain(outline.cover.as_deref()) {
            if !self.known.contains(name) {
                return Err(BookError::Missing(name.chars().take(MAX_NAME).collect()));
            }
        }
        let title = outline.title.as_deref().unwrap_or(title);
        let package = self.package(outline, identifier, title);
        self.write(PACKAGE, package.as_bytes(), true)?;
        self.write(NAV, nav(outline, title).as_bytes(), true)?;
        Ok(self.zip.finish()?)
    }

    fn write(&mut self, path: &str, content: &[u8], compress: bool) -> Result<(), BookError> {
        let method = if compress {
            CompressionMethod::Deflated
        } else {
            CompressionMethod::Stored
        };
        let options = SimpleFileOptions::default()
            .compression_method(method)
            .last_modified_time(zip::DateTime::default());
        self.zip.start_file(path, options)?;
        self.zip.write_all(content)?;
        Ok(())
    }

    fn package(&self, outline: &Outline, identifier: &str, title: &str) -> String {
        let language = outline.language.as_deref().filter(|tag| is_language(tag));
        let mut metadata = format!(
            "<dc:identifier id=\"book\">{}</dc:identifier><dc:title>{}</dc:title><dc:language>{}</dc:language><meta property=\"dcterms:modified\">{MODIFIED}</meta>",
            text(identifier),
            text(title),
            language.unwrap_or("und"),
        );
        for author in &outline.authors {
            put(
                &mut metadata,
                format_args!("<dc:creator>{}</dc:creator>", text(author)),
            );
        }
        let mut manifest = String::from(
            "<item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>",
        );
        let id_of = |name: &str| format!("part-{}", name.replace('.', "-"));
        for (name, media_type) in &self.names {
            let is_cover = outline.cover.as_ref() == Some(name);
            let properties = if is_cover {
                " properties=\"cover-image\""
            } else {
                ""
            };
            let id = id_of(name);
            put(
                &mut manifest,
                format_args!(
                    "<item id=\"{id}\" href=\"{name}\" media-type=\"{media_type}\"{properties}/>"
                ),
            );
        }
        let mut spine = String::new();
        for page in &outline.pages {
            let linear = if page.aside { " linear=\"no\"" } else { "" };
            put(
                &mut spine,
                format_args!("<itemref idref=\"{}\"{linear}/>", id_of(&page.name)),
            );
        }
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"book\"><metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">{metadata}</metadata><manifest>{manifest}</manifest><spine>{spine}</spine></package>\n"
        )
    }
}

fn nav(outline: &Outline, title: &str) -> String {
    let first = outline.pages.first().map(|page| OutlineEntry {
        title: title.to_owned(),
        depth: 0,
        target: page.name.clone(),
    });
    // The standard does not allow an empty list.
    let entries = if outline.contents.is_empty() {
        first.as_slice()
    } else {
        &outline.contents
    };
    let mut list = String::from("<ol>");
    let mut depth = 0;
    for (index, entry) in entries.iter().enumerate() {
        // Each entry goes at most one level deeper than the one before.
        let next = if index == 0 {
            0
        } else {
            entry.depth.min(depth + 1)
        };
        if next > depth {
            list.push_str("<ol>");
        } else if index > 0 {
            list.push_str("</li>");
            for _ in next..depth {
                list.push_str("</ol></li>");
            }
        }
        depth = next;
        let title = entry.title.trim();
        let title = if title.is_empty() { "-" } else { title };
        put(
            &mut list,
            format_args!(
                "<li><a href=\"{}\">{}</a>",
                text(&entry.target),
                text(title)
            ),
        );
    }
    list.push_str("</li>");
    for _ in 0..depth {
        list.push_str("</ol></li>");
    }
    list.push_str("</ol>");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\"><head><title>{}</title></head><body><nav epub:type=\"toc\">{list}</nav></body></html>\n",
        text(title)
    )
}

/// Writing to a string cannot fail.
fn put(output: &mut String, arguments: std::fmt::Arguments<'_>) {
    let _ = output.write_fmt(arguments);
}

/// A text of the original for XML, without the characters that XML does not allow.
fn text(raw: &str) -> String {
    let allowed: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .filter(|c| !matches!(c, '\u{FFFE}' | '\u{FFFF}'))
        .collect();
    escape(allowed.as_str()).into_owned()
}

fn page_of(target: &str) -> &str {
    target.split('#').next().unwrap_or_default()
}

fn is_language(tag: &str) -> bool {
    tag.len() <= 35
        && tag.split('-').all(|part| {
            (1..=8).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
}

/// The media type of a part, when its name is a simple one: `page-12.xhtml`.
fn media_type(name: &str) -> Option<&'static str> {
    let (stem, end) = name.split_once('.')?;
    let is_simple = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-';
    if stem.is_empty()
        || name.len() > MAX_NAME
        || name == "nav.xhtml"
        || !stem.bytes().all(is_simple)
    {
        return None;
    }
    let (_, media_type) = KINDS.iter().find(|(known, _)| *known == end)?;
    Some(media_type)
}

fn wrong_name(name: &str) -> BookError {
    BookError::Path(name.chars().take(MAX_NAME).collect())
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;
    use crate::Book;

    fn page(text: &str) -> String {
        format!(
            "<html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title/></head><body>{text}</body></html>"
        )
    }

    fn entry(title: &str, depth: u8, target: &str) -> OutlineEntry {
        OutlineEntry {
            title: title.to_owned(),
            depth,
            target: target.to_owned(),
        }
    }

    fn outline() -> Outline {
        Outline {
            title: Some("Fish & <chips>\u{1}".to_owned()),
            authors: vec!["Ana \"A\" Example".to_owned(), "Second".to_owned()],
            language: Some("en-GB".to_owned()),
            cover: Some("cover.png".to_owned()),
            pages: ["page-1.xhtml", "page-2.xhtml"]
                .map(|name| OutlinePage {
                    name: name.to_owned(),
                    aside: name.contains('2'),
                })
                .to_vec(),
            contents: vec![
                entry("One", 3, "page-1.xhtml"),
                entry("Deep", 5, "page-1.xhtml#deep"),
                entry("Two", 0, "page-2.xhtml"),
            ],
        }
    }

    fn write(outline: &Outline) -> Result<Vec<u8>, BookError> {
        let mut writer = EpubWriter::new(Cursor::new(Vec::new()), Limits::default())?;
        writer.add(
            "page-1.xhtml",
            page("<p>First.</p><h2 id=\"deep\">Deep</h2>").as_bytes(),
        )?;
        writer.add("page-2.xhtml", page("<p>Second.</p>").as_bytes())?;
        writer.add("cover.png", b"\x89PNG")?;
        Ok(writer
            .finish(outline, "urn:hash:1", "File name")?
            .into_inner())
    }

    #[test]
    fn writes_a_book_that_the_reader_understands() {
        let bytes = write(&outline()).unwrap();
        let book = Book::read(Cursor::new(&bytes), Limits::default()).unwrap();
        assert_eq!(book.metadata.title.as_deref(), Some("Fish & <chips>"));
        assert_eq!(book.metadata.authors, ["Ana \"A\" Example", "Second"]);
        assert_eq!(book.metadata.language.as_deref(), Some("en-GB"));
        assert_eq!(book.metadata.cover.as_deref(), Some("book/cover.png"));
        assert_eq!(book.sections.len(), 2);
        let contents: Vec<_> = book
            .contents()
            .into_iter()
            .map(|chapter| {
                (
                    chapter.title,
                    chapter.depth,
                    chapter.start.section,
                    chapter.start.offset,
                )
            })
            .collect();
        assert_eq!(
            contents,
            [
                ("One".to_owned(), 0, 0, 0),
                ("Deep".to_owned(), 1, 0, 6),
                ("Two".to_owned(), 0, 1, 0)
            ]
        );
        // The media type comes first and without compression, as the standard says.
        assert_eq!(&bytes[30..58], b"mimetypeapplication/epub+zip");
        assert_eq!(bytes, write(&outline()).unwrap());
    }

    #[test]
    fn uses_the_name_of_the_file_for_a_book_without_a_title() {
        let outline = Outline {
            title: None,
            contents: Vec::new(),
            language: Some("not a language".to_owned()),
            ..outline()
        };
        let book = Book::read(Cursor::new(write(&outline).unwrap()), Limits::default()).unwrap();
        assert_eq!(book.metadata.title.as_deref(), Some("File name"));
        assert_eq!(book.contents()[0].title, "File name");
    }

    #[test]
    fn refuses_names_that_are_not_simple() {
        let mut writer = EpubWriter::new(Cursor::new(Vec::new()), Limits::default()).unwrap();
        for name in [
            "../a.xhtml",
            "a/b.xhtml",
            "nav.xhtml",
            "package.opf",
            "a.js",
            ".css",
            "A.css",
            "a",
        ] {
            let result = writer.add(name, b"");
            assert!(
                matches!(result, Err(BookError::Path(_))),
                "{name}: {result:?}"
            );
        }
        writer.add("a.css", b"").unwrap();
        assert!(writer.add("a.css", b"").is_err());
    }

    #[test]
    fn refuses_an_outline_with_a_part_that_does_not_exist() {
        let missing = |change: fn(&mut Outline)| {
            let mut outline = outline();
            change(&mut outline);
            matches!(write(&outline), Err(BookError::Missing(_)))
        };
        assert!(missing(
            |outline| outline.cover = Some("other.png".to_owned())
        ));
        assert!(missing(
            |outline| outline.pages[0].name = "x.xhtml".to_owned()
        ));
        assert!(missing(
            |outline| outline.contents[0].target = "https://a.example/".to_owned()
        ));
    }

    #[test]
    fn stops_at_the_limits() {
        let limits = Limits {
            total_bytes: 10,
            ..Limits::default()
        };
        let mut writer = EpubWriter::new(Cursor::new(Vec::new()), limits).unwrap();
        writer.add("a.css", b"123456").unwrap();
        let result = writer.add("b.css", b"123456");
        assert!(matches!(result, Err(BookError::Limit { .. })), "{result:?}");
    }
}
