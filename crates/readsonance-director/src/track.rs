use std::collections::BTreeSet;
use std::time::Duration;

use readsonance_book::Locator;
use readsonance_music::catalog::{Name, TrackId, VideoId};
use readsonance_music::vocabulary::{Tags, Vocals};
use serde::{Deserialize, Serialize};

/// The number of a music file on this device.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct FileId(pub i64);

/// A place where a track can be played. A file comes first, because it has no ads and needs no
/// browser.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    /// A music file on this device.
    File(FileId),
    /// A video of YouTube.
    Youtube(VideoId),
}

/// A player, which can be there or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SourceKind {
    /// Plays the files of this device.
    Files,
    /// The tab of the browser that the extension controls.
    Youtube,
}

impl Source {
    /// The player that this source needs.
    pub fn kind(&self) -> SourceKind {
        match self {
            Self::File(_) => SourceKind::Files,
            Self::Youtube(_) => SourceKind::Youtube,
        }
    }
}

/// Where the music comes from, as a person says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Style {
    /// Series and films of anime.
    Anime,
    /// Videogames.
    Game,
    /// Music that was made to be in the background.
    Ambient,
}

/// A track that the director can choose.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// The ID in Readsonance.
    pub id: TrackId,
    /// Where it can be played.
    pub sources: BTreeSet<Source>,
    /// What it is like.
    pub tags: Tags,
    /// How it uses voices, if that is known.
    pub vocals: Option<Vocals>,
    /// Where it comes from, if that is known.
    pub style: Option<Style>,
    /// The game, the series, the film or the album.
    pub soundtrack: Option<Name>,
    /// Whether it was made to repeat without an end.
    pub is_loop: bool,
    /// Its length, if that is known.
    pub length: Option<Duration>,
    /// Where its most intense part starts, if one stands out.
    pub peak: Option<Duration>,
}

/// What the person chose for the book. It is stored outside of the director.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choices {
    /// Leaves out the tracks of the other styles.
    pub style: Option<Style>,
    /// Tracks that never play.
    pub blocked: BTreeSet<TrackId>,
    /// The only track of the book.
    pub book_lock: Option<TrackId>,
    /// The track of a scene, by a place inside the scene. A place and not a number, because the
    /// scenes move while the book is analyzed.
    pub scene_locks: Vec<(Locator, TrackId)>,
    /// Allows songs with words. Speech never plays.
    pub lyrics: bool,
}
