//! Finds which files, videos and tracks of the catalog are the same track.

use std::collections::BTreeMap;

use readsonance_library::{LocalTrack, OwnVideo, Twin};
use readsonance_music::catalog::{CatalogTrack, Link, TrackId, VideoId};
use readsonance_music::vocabulary::Style;
use readsonance_music::{is_soundtrack_of, name_key};

/// What the person has of one track.
#[derive(Default)]
pub(crate) struct Parts {
    pub(crate) files: Vec<LocalTrack>,
    pub(crate) videos: Vec<OwnVideo>,
}

/// The files and the videos of each track.
pub(crate) struct Joined {
    /// Those of each track of the catalog, in the same order.
    pub(crate) catalog: Vec<Parts>,
    /// The tracks that the catalog does not have.
    pub(crate) alone: BTreeMap<TrackId, Parts>,
}

/// Where a file or a track of the catalog went.
enum Place {
    Catalog(usize),
    Alone(TrackId),
}

impl Joined {
    /// Joins a file with a track of the catalog when exactly one matches. A video joins the track
    /// of the catalog that has it, or else the one that the person chose.
    pub(crate) fn new(
        catalog: &[(Style, CatalogTrack)],
        files: Vec<LocalTrack>,
        videos: Vec<OwnVideo>,
    ) -> Self {
        let index = Index::new(catalog);
        let mut joined = Self {
            catalog: catalog.iter().map(|_| Parts::default()).collect(),
            alone: BTreeMap::new(),
        };
        let mut places: BTreeMap<TrackId, Place> = catalog
            .iter()
            .enumerate()
            .map(|(number, (_, track))| (track.id.clone(), Place::Catalog(number)))
            .collect();
        for track in files {
            let place = match index.find(catalog, &track) {
                Some(number) => Place::Catalog(number),
                None => Place::Alone(track.id.clone()),
            };
            let id = track.id.clone();
            joined.at(&place).files.push(track);
            places.insert(id, place);
        }
        for video in videos {
            let known = index.videos.get(&video.video).copied().map(Place::Catalog);
            let twin = match &video.twin {
                Twin::Track(id) => places.get(id),
                Twin::Unknown | Twin::Nobody => None,
            };
            // The twin can be on another device. The video plays without it.
            let alone = Place::Alone(video.id.clone());
            let place = known.as_ref().or(twin).unwrap_or(&alone);
            joined.at(place).videos.push(video);
        }
        joined
    }

    fn at(&mut self, place: &Place) -> &mut Parts {
        match place {
            Place::Catalog(number) => &mut self.catalog[*number],
            Place::Alone(id) => self.alone.entry(id.clone()).or_default(),
        }
    }
}

/// Finds the track of the catalog that a file has.
struct Index {
    recordings: BTreeMap<String, Vec<usize>>,
    titles: BTreeMap<String, Vec<usize>>,
    videos: BTreeMap<VideoId, usize>,
}

impl Index {
    fn new(catalog: &[(Style, CatalogTrack)]) -> Self {
        let mut index = Self {
            recordings: BTreeMap::new(),
            titles: BTreeMap::new(),
            videos: BTreeMap::new(),
        };
        for (number, (_, track)) in catalog.iter().enumerate() {
            for Link::Youtube(video) in &track.links {
                index.videos.insert(video.clone(), number);
            }
            if let Some(recording) = &track.musicbrainz {
                let known = index.recordings.entry(recording.to_string()).or_default();
                known.push(number);
            }
            let title = name_key(track.title.as_str());
            if !title.is_empty() {
                index.titles.entry(title).or_default().push(number);
            }
        }
        index
    }

    fn find(&self, catalog: &[(Style, CatalogTrack)], track: &LocalTrack) -> Option<usize> {
        let recording = track.recording.as_deref().map(str::to_ascii_lowercase);
        if let Some([only]) = recording
            .and_then(|recording| self.recordings.get(&recording))
            .map(Vec::as_slice)
        {
            return Some(*only);
        }
        let artist = track.artist.as_deref().map(name_key);
        let is_same = |(_, known): &(Style, CatalogTrack)| {
            let has_album = known.work.as_ref().is_some_and(|work| {
                let album = track.album.as_deref().unwrap_or_default();
                is_soundtrack_of(album, work.as_str())
            });
            let has_artist = artist
                .as_ref()
                .is_some_and(|artist| *artist == name_key(known.artist.as_str()));
            has_album || has_artist
        };
        let mut same = self
            .titles
            .get(&name_key(&track.title))?
            .iter()
            .copied()
            .filter(|number| catalog.get(*number).is_some_and(is_same));
        same.next().filter(|_| same.next().is_none())
    }
}
