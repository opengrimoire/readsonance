//! The texts that a music file has about itself.

use symphonia::core::formats::FormatReader;
use symphonia::core::meta::{RawTag, RawValue, StandardTag, Tag};

use crate::catalog::{Isrc, Name, RecordingId};
use crate::words::words;

/// A shorter text in the place of the lyrics is only a note, such as "Instrumental".
const LEAST_LYRICS: usize = 100;

/// What a music file says about itself. The texts can be wrong or missing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Labels {
    /// The title.
    pub title: Option<Name>,
    /// Who made it.
    pub artist: Option<Name>,
    /// The album.
    pub album: Option<Name>,
    /// The genre.
    pub genre: Option<Name>,
    /// The number of the track in its album.
    pub number: Option<u32>,
    /// The recording in MusicBrainz.
    pub musicbrainz: Option<RecordingId>,
    /// The international code of the recording.
    pub isrc: Option<Isrc>,
    /// Whether the file has the words of a song.
    pub lyrics: bool,
}

impl Labels {
    /// Reads the labels of an open file. The first text of each kind wins.
    pub(crate) fn read(format: &mut dyn FormatReader) -> Self {
        let mut labels = Self::default();
        let mut album_artist = None;
        let mut metadata = format.metadata();
        while let Some(revision) = metadata.current() {
            let tracks = revision.per_track.iter().map(|track| &track.metadata);
            for part in std::iter::once(&revision.media).chain(tracks) {
                for tag in &part.tags {
                    match standard(tag) {
                        Some(StandardTag::AlbumArtist(text)) => fill(&mut album_artist, &text),
                        Some(tag) => labels.add(&tag),
                        None => {}
                    }
                }
            }
            if metadata.pop().is_none() {
                break;
            }
        }
        labels.artist = labels.artist.or(album_artist);
        labels
    }

    /// A text that is the same in two files of one recording, such as a FLAC and an MP3. The
    /// length has to agree too. A title alone is not enough, because many albums have a "Prologue".
    pub fn identity(&self) -> Option<String> {
        let title = self.title.as_ref()?;
        if self.album.is_none() && self.artist.is_none() {
            return None;
        }
        let text = |name: &Option<Name>| name.as_ref().map(|name| words(name.as_str()));
        let parts = [
            Some(words(title.as_str())),
            text(&self.album),
            text(&self.artist),
            self.number.map(|number| number.to_string()),
        ];
        Some(parts.map(Option::unwrap_or_default).join("|"))
    }

    fn add(&mut self, tag: &StandardTag) {
        match tag {
            StandardTag::TrackTitle(text) => fill(&mut self.title, text),
            StandardTag::Artist(text) => fill(&mut self.artist, text),
            StandardTag::Album(text) => fill(&mut self.album, text),
            StandardTag::Genre(text) => fill(&mut self.genre, text),
            StandardTag::TrackNumber(number) => {
                self.number = self.number.or(u32::try_from(*number).ok());
            }
            // The most used programs write the recording in the field of the track.
            StandardTag::MusicBrainzRecordingId(text) | StandardTag::MusicBrainzTrackId(text) => {
                if self.musicbrainz.is_none() {
                    self.musicbrainz = RecordingId::try_from(text.trim().to_ascii_lowercase()).ok();
                }
            }
            StandardTag::IdentIsrc(text) => {
                if self.isrc.is_none() {
                    self.isrc = Isrc::try_from(text.trim().replace('-', "").to_uppercase()).ok();
                }
            }
            StandardTag::Lyrics(text) => {
                self.lyrics |= text.chars().nth(LEAST_LYRICS).is_some();
            }
            _ => {}
        }
    }
}

/// The meaning of a tag. Many programs write the usual names in Matroska files, and the decoder
/// knows only the official ones.
fn standard(tag: &Tag) -> Option<StandardTag> {
    if tag.std.is_some() {
        return tag.std.clone();
    }
    let RawTag { key, value, .. } = &tag.raw;
    let RawValue::String(text) = value else {
        return None;
    };
    let name = key.split_once('@').map_or(key.as_str(), |(_, name)| name);
    let text = text.clone();
    match name.to_ascii_lowercase().as_str() {
        "title" => Some(StandardTag::TrackTitle(text)),
        "artist" => Some(StandardTag::Artist(text)),
        "album" => Some(StandardTag::Album(text)),
        "album_artist" | "albumartist" => Some(StandardTag::AlbumArtist(text)),
        "genre" => Some(StandardTag::Genre(text)),
        "track" | "tracknumber" | "part_number" => {
            let number = text.split('/').next()?.trim().parse().ok()?;
            Some(StandardTag::TrackNumber(number))
        }
        _ => None,
    }
}

fn fill(slot: &mut Option<Name>, text: &str) {
    if slot.is_none() {
        *slot = Name::cleaned(text);
    }
}
