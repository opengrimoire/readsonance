//! Reads an EPUB into sections, paragraphs and locators.
//!
//! A book is hostile input. [`Limits`] bounds everything that a file can ask for, and a path never
//! leaves the archive. Text is parsed as XML first and as HTML only when it is not valid XML,
//! because browsers and `foliate-js` do the same.

mod archive;
mod document;
mod epub;
mod error;
mod limits;
mod locator;
mod path;
mod search;
mod text;

pub use archive::Archive;
pub use document::{Attribute, Document, Namespace, Node, NodeData, NodeId};
pub use epub::{Book, Chapter, Metadata, Section};
pub use error::{BookError, LimitKind};
pub use limits::Limits;
pub use locator::{CONTEXT_CHARACTERS, Locator, is_counted};
pub use search::Found;
pub use text::{Paragraph, ParagraphKind};
