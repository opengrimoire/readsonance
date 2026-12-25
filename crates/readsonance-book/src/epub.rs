//! The package of an EPUB: metadata, reading order and text.

use std::io::{Read, Seek};

use crate::archive::{Archive, limit};
use serde::{Deserialize, Serialize};

use crate::document::{Document, NodeId, Step};
use crate::error::{BookError, LimitKind};
use crate::limits::Limits;
use crate::locator::{Locator, context_at, find_context};
use crate::path::{fragment, resolve};
use crate::search::{Found, Query};
use crate::text::{Paragraph, SectionText, read_section};

const CONTAINER: &str = "META-INF/container.xml";
const ENCRYPTION: &str = "META-INF/encryption.xml";
const RIGHTS: [&str; 3] = [
    "META-INF/rights.xml",
    "META-INF/license.lcpl",
    "META-INF/sinf.xml",
];

/// Two ways to hide fonts that are not DRM. The text stays readable.
const FONT_ALGORITHMS: [&str; 2] = [
    "http://www.idpf.org/2008/embedding",
    "http://ns.adobe.com/pdf/enc#RC",
];

const TEXT_TYPES: [&str; 3] = ["application/xhtml+xml", "text/html", "text/x-oeb1-document"];

/// What a book says about itself. All of it is untrusted text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Metadata {
    /// Title.
    pub title: Option<String>,
    /// Authors, in order.
    pub authors: Vec<String>,
    /// Language code, such as `es` or `en-GB`.
    pub language: Option<String>,
    /// Path of the cover image in the archive.
    pub cover: Option<String>,
}

/// An entry of the table of contents, as the file states it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ContentsEntry {
    title: String,
    depth: u8,
    path: String,
    fragment: Option<String>,
}

/// An entry of the table of contents, with its place.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Chapter {
    /// Its title. It can be empty.
    pub title: String,
    /// How deep it is in the table, from 0.
    pub depth: u8,
    /// Where it starts.
    pub start: Locator,
}

/// One document in the reading order.
#[derive(Clone, Debug)]
pub struct Section {
    /// Path in the archive.
    pub path: String,
    /// Its paragraphs. Empty when the document is an image or is missing.
    pub paragraphs: Vec<Paragraph>,
    text: SectionText,
}

impl Section {
    /// Number of counted characters.
    pub fn length(&self) -> u32 {
        u32::try_from(self.text.counted.len()).unwrap_or(u32::MAX)
    }
}

/// The text of a book.
#[derive(Clone, Debug)]
pub struct Book {
    /// What the book says about itself.
    pub metadata: Metadata,
    /// The documents in reading order. The index is the same as in the reader.
    pub sections: Vec<Section>,
    contents: Vec<ContentsEntry>,
}

struct ManifestItem {
    id: String,
    path: String,
    media_type: String,
    properties: String,
}

impl Book {
    /// Reads the text of a whole book.
    ///
    /// A section that is missing or that is not text stays empty, so that the indexes stay the
    /// same as in the reader.
    ///
    /// # Errors
    ///
    /// Fails when the file is not an EPUB, is protected, or breaks a limit.
    pub fn read<R: Read + Seek>(file: R, limits: Limits) -> Result<Self, BookError> {
        let mut archive = Archive::open(file, limits)?;
        reject_drm(&mut archive)?;
        let package_path = package_path(&mut archive)?;
        let text = archive.read_text(&package_path)?;
        let package = Document::parse_xml(&text, &package_path, archive.limits())?;
        let manifest = read_manifest(&package, &package_path);
        let spine = read_spine(&package, &manifest);
        if spine.len() > archive.limits().sections {
            return Err(limit(LimitKind::Sections, &package_path));
        }
        let contents = read_contents(&mut archive, &package, &manifest)?;
        let mut sections = Vec::with_capacity(spine.len());
        for item in spine {
            sections.push(read_spine_item(&mut archive, item)?);
        }
        Ok(Self {
            metadata: read_metadata(&package, &manifest),
            sections,
            contents,
        })
    }

    /// The locator of a place. An offset after the end becomes the end.
    pub fn locator(&self, section: u32, offset: u32) -> Option<Locator> {
        let counted = &self.sections.get(section as usize)?.text.counted;
        let offset = offset.min(u32::try_from(counted.len()).ok()?);
        Some(Locator {
            section,
            offset,
            context: context_at(counted, offset as usize),
        })
    }

    /// Finds the place of a locator, also when the file changed since it was made.
    ///
    /// It looks in the same section first and then in the other ones, from near to far. When the
    /// text is gone, it returns the nearest valid place.
    pub fn resolve(&self, locator: Locator) -> Option<Locator> {
        let last = u32::try_from(self.sections.len()).ok()?.checked_sub(1)?;
        let home = locator.section.min(last);
        let mut order: Vec<u32> = (0..=last).collect();
        order.sort_by_key(|section| section.abs_diff(home));
        order
            .into_iter()
            .find_map(|section| {
                let counted = &self.sections[section as usize].text.counted;
                let near = if section == home { locator.offset } else { 0 };
                let offset = find_context(counted, locator.context, near as usize)?;
                self.locator(section, u32::try_from(offset).ok()?)
            })
            .or_else(|| self.locator(home, locator.offset))
    }

    /// The table of contents, in the order of the book. An entry whose document is not in the
    /// reading order is left out.
    pub fn contents(&self) -> Vec<Chapter> {
        self.contents
            .iter()
            .filter_map(|entry| {
                let index = self
                    .sections
                    .iter()
                    .position(|section| section.path == entry.path)?;
                let offset = entry
                    .fragment
                    .as_ref()
                    .and_then(|wanted| {
                        let anchors = &self.sections[index].text.anchors;
                        anchors.iter().find(|(id, _)| id == wanted)
                    })
                    .map_or(0, |(_, offset)| *offset);
                Some(Chapter {
                    title: entry.title.clone(),
                    depth: entry.depth,
                    start: self.locator(u32::try_from(index).ok()?, offset)?,
                })
            })
            .collect()
    }

    /// Where the chapters start, in reading order and without two at the same place.
    pub fn chapters(&self) -> Vec<Chapter> {
        let mut chapters = self.contents();
        chapters.sort_by_key(|chapter| (chapter.start.section, chapter.start.offset));
        chapters.dedup_by_key(|chapter| (chapter.start.section, chapter.start.offset));
        chapters
    }

    /// Finds a text in the whole book. Letter case and accents do not matter.
    ///
    /// It stops after `limit` results. A result never crosses two paragraphs.
    pub fn search(&self, query: &str, limit: usize) -> Vec<Found> {
        let query = Query::new(query);
        let mut found = Vec::new();
        for (section, index) in self.sections.iter().zip(0_u32..) {
            for place in section.paragraphs.iter().flat_map(|p| query.find(p)) {
                if found.len() == limit {
                    return found;
                }
                if let Some(start) = self.locator(index, place.start) {
                    found.push(place.at(start));
                }
            }
        }
        found
    }
}

/// Rejects a book whose text is encrypted. The app never removes a protection.
fn reject_drm<R: Read + Seek>(archive: &mut Archive<R>) -> Result<(), BookError> {
    if RIGHTS.iter().any(|name| archive.contains(name)) {
        return Err(BookError::Drm);
    }
    if !archive.contains(ENCRYPTION) {
        return Ok(());
    }
    let text = archive.read_text(ENCRYPTION)?;
    let document = Document::parse_xml(&text, ENCRYPTION, archive.limits())?;
    let hides_text = document
        .elements(Document::ROOT)
        .filter(|id| document.name(*id) == Some("EncryptedData"))
        .any(|data| {
            let algorithm = document
                .find(data, "EncryptionMethod")
                .and_then(|method| document.attribute(method, "Algorithm"));
            !algorithm.is_some_and(|name| FONT_ALGORITHMS.contains(&name))
        });
    if hides_text {
        Err(BookError::Drm)
    } else {
        Ok(())
    }
}

fn package_path<R: Read + Seek>(archive: &mut Archive<R>) -> Result<String, BookError> {
    let text = archive.read_text(CONTAINER)?;
    let container = Document::parse_xml(&text, CONTAINER, archive.limits())?;
    let rootfile = container
        .find(Document::ROOT, "rootfile")
        .and_then(|id| container.attribute(id, "full-path"))
        .ok_or(BookError::Structure("the container names no package"))?;
    resolve("", rootfile)
}

fn read_manifest(package: &Document, package_path: &str) -> Vec<ManifestItem> {
    let attribute = |id: NodeId, name: &str| package.attribute(id, name).unwrap_or_default();
    package
        .elements(Document::ROOT)
        .filter(|id| package.name(*id) == Some("item"))
        .filter_map(|id| {
            Some(ManifestItem {
                id: attribute(id, "id").to_owned(),
                // An item outside the archive cannot be part of the text.
                path: resolve(package_path, attribute(id, "href")).ok()?,
                media_type: attribute(id, "media-type").to_ascii_lowercase(),
                properties: attribute(id, "properties").to_owned(),
            })
        })
        .collect()
}

fn read_spine<'m>(package: &Document, manifest: &'m [ManifestItem]) -> Vec<&'m ManifestItem> {
    package
        .elements(Document::ROOT)
        .filter(|id| package.name(*id) == Some("itemref"))
        .filter_map(|id| package.attribute(id, "idref"))
        .filter_map(|wanted| manifest.iter().find(|item| item.id == wanted))
        .collect()
}

fn read_spine_item<R: Read + Seek>(
    archive: &mut Archive<R>,
    item: &ManifestItem,
) -> Result<Section, BookError> {
    let is_text = TEXT_TYPES.contains(&item.media_type.as_str());
    let text = if is_text && archive.contains(&item.path) {
        let content = archive.read_text(&item.path)?;
        read_section(&Document::parse_section(
            &content,
            &item.path,
            archive.limits(),
        )?)
    } else {
        SectionText::default()
    };
    Ok(Section {
        path: item.path.clone(),
        paragraphs: text.paragraphs.clone(),
        text,
    })
}

fn read_metadata(package: &Document, manifest: &[ManifestItem]) -> Metadata {
    let texts = |name: &str| {
        package
            .elements(Document::ROOT)
            .filter(|id| package.name(*id) == Some(name))
            .map(|id| join_words(&package.text(id)))
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
    };
    Metadata {
        title: texts("title").into_iter().next(),
        authors: texts("creator"),
        language: texts("language").into_iter().next(),
        cover: find_cover(package, manifest),
    }
}

fn find_cover(package: &Document, manifest: &[ManifestItem]) -> Option<String> {
    let has_property = |item: &&ManifestItem| {
        item.properties
            .split_whitespace()
            .any(|property| property == "cover-image")
    };
    let named_in_metadata = || {
        let wanted = package
            .elements(Document::ROOT)
            .filter(|id| package.name(*id) == Some("meta"))
            .find(|id| package.attribute(*id, "name") == Some("cover"))
            .and_then(|id| package.attribute(id, "content"))?;
        manifest.iter().find(|item| item.id == wanted)
    };
    manifest
        .iter()
        .find(has_property)
        .or_else(named_in_metadata)
        .filter(|item| item.media_type.starts_with("image/"))
        .map(|item| item.path.clone())
}

fn read_contents<R: Read + Seek>(
    archive: &mut Archive<R>,
    package: &Document,
    manifest: &[ManifestItem],
) -> Result<Vec<ContentsEntry>, BookError> {
    let navigation = manifest
        .iter()
        .find(|item| item.properties.split_whitespace().any(|name| name == "nav"))
        .filter(|item| archive.contains(&item.path));
    if let Some(item) = navigation {
        let text = archive.read_text(&item.path)?;
        let document = Document::parse_section(&text, &item.path, archive.limits())?;
        return Ok(read_navigation(&document, &item.path));
    }
    let ncx_id = package
        .find(Document::ROOT, "spine")
        .and_then(|spine| package.attribute(spine, "toc"));
    let ncx = manifest
        .iter()
        .find(|item| Some(item.id.as_str()) == ncx_id)
        .or_else(|| {
            manifest
                .iter()
                .find(|item| item.media_type == "application/x-dtbncx+xml")
        })
        .filter(|item| archive.contains(&item.path));
    let Some(item) = ncx else {
        return Ok(Vec::new());
    };
    let text = archive.read_text(&item.path)?;
    // A broken table of contents does not stop the reading.
    match Document::parse_xml(&text, &item.path, archive.limits()) {
        Ok(document) => Ok(read_ncx(&document, &item.path)),
        Err(BookError::Structure(_)) => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

fn read_navigation(document: &Document, path: &str) -> Vec<ContentsEntry> {
    let navigation = document
        .elements(Document::ROOT)
        .filter(|id| document.name(*id) == Some("nav"))
        .find(|id| {
            document
                .attribute(*id, "epub:type")
                .is_some_and(|types| types.split_whitespace().any(|name| name == "toc"))
        });
    let Some(navigation) = navigation else {
        return Vec::new();
    };
    read_levels(document, navigation, "ol", |id, depth| {
        if document.name(id) != Some("a") {
            return None;
        }
        let href = document.attribute(id, "href")?;
        contents_entry(path, href, &document.text(id), depth)
    })
}

fn read_ncx(document: &Document, path: &str) -> Vec<ContentsEntry> {
    read_levels(document, Document::ROOT, "navPoint", |point, depth| {
        if document.name(point) != Some("navPoint") {
            return None;
        }
        let child = |name: &str| {
            document
                .children(point)
                .iter()
                .copied()
                .find(|id| document.name(*id) == Some(name))
        };
        let href = document.attribute(child("content")?, "src")?;
        contents_entry(path, href, &document.text(child("navLabel")?), depth)
    })
}

/// Reads entries and counts how many elements with the name of a level are around each one.
fn read_levels(
    document: &Document,
    root: NodeId,
    level: &str,
    read: impl Fn(NodeId, u8) -> Option<ContentsEntry>,
) -> Vec<ContentsEntry> {
    let mut levels: u8 = 0;
    let mut entries = Vec::new();
    for step in document.walk(root) {
        match step {
            Step::Enter(id) => {
                if document.name(id) == Some(level) {
                    levels = levels.saturating_add(1);
                }
                entries.extend(read(id, levels.saturating_sub(1)));
            }
            Step::Leave(id) => {
                if document.name(id) == Some(level) {
                    levels = levels.saturating_sub(1);
                }
            }
        }
    }
    entries
}

fn contents_entry(base: &str, href: &str, title: &str, depth: u8) -> Option<ContentsEntry> {
    Some(ContentsEntry {
        title: join_words(title),
        depth,
        path: resolve(base, href).ok()?,
        fragment: fragment(href),
    })
}

fn join_words(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
