//! Keeps the books, the positions and the choices of a person, in one folder.
//!
//! Everything that a person changes is a [`Change`]: one field of one record, with a clock. The
//! latest clock wins for each field, so two devices that exchange their changes agree without
//! knowing what the fields mean. A deletion is a field too.
//!
//! The folder holds a database, a copy of each book and its cover. A book of another format has its
//! file and the EPUB that a converter made from it. A book is known by the hash of
//! the file that the person added, so two devices that add the same file have the same book.

mod analysis;
mod arrivals;
mod book_choices;
mod books;
mod changes;
mod clock;
mod conversions;
mod error;
mod id;
mod merge;
mod music;
mod peers;
mod positions;
mod preferences;
mod store;

pub use arrivals::BookElsewhere;
pub use book_choices::{BookChoice, BookChoices, BookTheme, MOST_THEME_TRACKS};
pub use books::{Added, BookEntry, Contents, SectionEntry};
pub use changes::{Change, Kind};
pub use clock::{Clock, SystemTime, TimeSource};
pub use conversions::{Conversion, Original, Stored, Warning, WarningKind};
pub use error::LibraryError;
pub use id::{BookId, DeviceId, Fingerprint};
pub use merge::{MOST_AHEAD, Merged, PAGE_CHANGES, Page};
pub use music::{
    Correction, FailedFile, HeardTrack, LocalTrack, MusicCount, MusicFolder, OwnVideo, Scan,
    ScanProgress, TagGroup, TrackChoices, Twin, UnheardFile,
};
pub use peers::{MOST_PEERS, Peer, device_name};
pub use positions::Position;
pub use store::Library;
