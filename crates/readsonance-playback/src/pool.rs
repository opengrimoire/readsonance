use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use readsonance_director::{FileId, Source, Track};
use readsonance_library::{LocalTrack, TrackChoices};
use readsonance_music::catalog::{CatalogTrack, Claims, Link, Name, Origin, TrackId, VideoId};
use readsonance_music::vocabulary::{Style, Tags};
use readsonance_music::{is_soundtrack_of, name_key};
use serde::Serialize;

/// Where the tags of a track come from, from the most to the least trusted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum TagsFrom {
    /// A person who knows the track.
    Person,
    /// The analysis of the sound.
    Sound,
    /// The general knowledge of a model that did not hear it.
    Assistant,
    /// Only its title and the names around it.
    Words,
}

/// A track that can play, with what a person wants to see of it.
#[derive(Clone, Debug, PartialEq)]
pub struct PoolTrack {
    /// What the director needs.
    pub track: Track,
    /// The title.
    pub title: String,
    /// Who made it.
    pub artist: Option<String>,
    /// The album of the file, or the work of the catalog.
    pub album: Option<String>,
    /// The number in the album.
    pub number: Option<u32>,
    /// The most trusted origin of its tags. Nothing when it has no tags.
    pub tags_from: Option<TagsFrom>,
    /// The other IDs of the same track. A choice of the person counts for all of them.
    pub also: Vec<TrackId>,
    /// What the person said about it.
    pub said: TrackChoices,
}

/// All tracks that the person has, from the files of this device and the catalog.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pool {
    tracks: BTreeMap<TrackId, PoolTrack>,
    /// How loud the files feel, in LUFS.
    volumes: BTreeMap<FileId, f32>,
    blocked: BTreeSet<TrackId>,
    /// The ID in the pool of a track with more than one.
    names: BTreeMap<TrackId, TrackId>,
}

impl Pool {
    /// Joins the files with the catalog and with what the person said. A file and a track of the
    /// catalog are the same only when exactly one track matches.
    pub fn new(
        catalog: &[(Style, CatalogTrack)],
        local: Vec<LocalTrack>,
        choices: &BTreeMap<TrackId, TrackChoices>,
    ) -> Self {
        let index = Index::new(catalog);
        let mut joined: BTreeMap<usize, Vec<LocalTrack>> = BTreeMap::new();
        let mut alone = Vec::new();
        for track in local {
            match index.find(catalog, &track) {
                Some(found) => joined.entry(found).or_default().push(track),
                None => alone.push(track),
            }
        }
        let mut pool = Self::default();
        for (number, entry) in catalog.iter().enumerate() {
            let files = joined.remove(&number).unwrap_or_default();
            pool.add(entry.1.id.clone(), Some(entry), &files, choices);
        }
        for track in alone {
            pool.add(track.id.clone(), None, &[track], choices);
        }
        pool
    }

    /// The track with an ID, also with another ID of the same track.
    pub fn track(&self, id: &TrackId) -> Option<&PoolTrack> {
        self.tracks.get(self.names.get(id).unwrap_or(id))
    }

    /// Takes some videos away from their tracks.
    pub(crate) fn leave_out<Since>(&mut self, videos: &BTreeMap<VideoId, Since>) {
        for track in self.tracks.values_mut() {
            track.track.sources.retain(|source| match source {
                Source::File(_) => true,
                Source::Youtube(video) => !videos.contains_key(video),
            });
        }
    }

    /// Every track.
    pub fn tracks(&self) -> impl ExactSizeIterator<Item = &PoolTrack> {
        self.tracks.values()
    }

    /// Whether the person never wants to hear a track.
    pub fn is_blocked(&self, id: &TrackId) -> bool {
        self.blocked.contains(self.names.get(id).unwrap_or(id))
    }

    /// The tracks that the person never wants to hear.
    pub fn blocked(&self) -> &BTreeSet<TrackId> {
        &self.blocked
    }

    /// How loud a file feels, in LUFS. Nothing before its analysis.
    pub fn volume(&self, file: FileId) -> Option<f32> {
        self.volumes.get(&file).copied()
    }

    fn add(
        &mut self,
        id: TrackId,
        entry: Option<&(Style, CatalogTrack)>,
        files: &[LocalTrack],
        choices: &BTreeMap<TrackId, TrackChoices>,
    ) {
        let also: Vec<TrackId> = files
            .iter()
            .map(|file| file.id.clone())
            .filter(|other| *other != id)
            .collect();
        let mut said = TrackChoices::default();
        for choices in std::iter::once(&id)
            .chain(&also)
            .filter_map(|id| choices.get(id))
        {
            said.fill_from(choices);
        }
        let (claims, tags_from) = known(&said, entry.map(|(_, track)| track), files);
        let first = files.first();
        let work = entry.and_then(|(_, track)| track.work.as_ref());
        let album = work
            .map(ToString::to_string)
            .or_else(|| first?.album.clone());
        let sources = sources(entry.map(|(_, track)| track), files);
        for file in files {
            let Some(heard) = &file.heard else { continue };
            let volumes = file.files.iter().map(|file| (FileId(*file), heard.volume));
            self.volumes.extend(volumes);
        }
        if said.blocked {
            self.blocked.insert(id.clone());
        }
        for other in &also {
            self.names.insert(other.clone(), id.clone());
        }
        let in_seconds = |value: f64| Duration::try_from_secs_f64(value).ok();
        let track = PoolTrack {
            title: match (entry, first) {
                (Some((_, track)), _) => track.title.to_string(),
                (None, Some(file)) => file.title.clone(),
                (None, None) => String::new(),
            },
            artist: match entry {
                Some((_, track)) => Some(track.artist.to_string()),
                None => first.and_then(|file| file.artist.clone()),
            },
            number: first.and_then(|file| file.number),
            tags_from,
            also,
            track: Track {
                id: id.clone(),
                sources,
                tags: claims.tags,
                vocals: claims.vocals,
                style: said
                    .style
                    .or(entry.map(|(style, _)| *style))
                    .or_else(|| files.iter().find_map(|file| file.words.style)),
                soundtrack: album.as_deref().and_then(Name::cleaned),
                is_loop: files.iter().any(|file| file.words.is_loop),
                length: files.iter().find_map(|file| in_seconds(file.seconds?)),
                peak: files
                    .iter()
                    .find_map(|file| in_seconds(file.heard.as_ref()?.peak?)),
            },
            album,
            said,
        };
        self.tracks.insert(id, track);
    }
}

fn sources(entry: Option<&CatalogTrack>, files: &[LocalTrack]) -> BTreeSet<Source> {
    let videos = entry.into_iter().flat_map(|track| &track.links);
    files
        .iter()
        .flat_map(|file| &file.files)
        .map(|file| Source::File(FileId(*file)))
        .chain(videos.map(|Link::Youtube(video)| Source::Youtube(video.clone())))
        .collect()
}

/// What is known about a track. For each part, the most trusted origin wins.
fn known(
    said: &TrackChoices,
    entry: Option<&CatalogTrack>,
    files: &[LocalTrack],
) -> (Claims, Option<TagsFrom>) {
    let recorded = |origin| entry.and_then(|track| track.claims.get(&origin)).cloned();
    let heard = files.iter().filter_map(|file| {
        let tags = &file.heard.as_ref()?.tags;
        Some(Claims {
            tags: tags.tags.clone(),
            instruments: tags.instruments.clone(),
            vocals: Some(tags.vocals),
        })
    });
    let words = files.iter().map(|file| Claims {
        tags: file.words.tags.clone(),
        vocals: file.words.vocals,
        ..Claims::default()
    });
    let by_trust = std::iter::once(said.claims.clone())
        .chain(recorded(Origin::Person))
        .map(|claims| (TagsFrom::Person, claims))
        .chain(
            heard
                .chain(recorded(Origin::Analysis))
                .map(|claims| (TagsFrom::Sound, claims)),
        )
        .chain(recorded(Origin::Assistant).map(|claims| (TagsFrom::Assistant, claims)))
        .chain(words.map(|claims| (TagsFrom::Words, claims)));
    let mut known = Claims::default();
    let mut from = None;
    for (origin, claims) in by_trust {
        if claims.tags != Tags::default() {
            from = from.or(Some(origin));
        }
        known.fill_from(&claims);
    }
    said.clear_empty(&mut known);
    (known, from)
}

/// Finds the track of the catalog that a file has.
struct Index {
    recordings: BTreeMap<String, Vec<usize>>,
    titles: BTreeMap<String, Vec<usize>>,
}

impl Index {
    fn new(catalog: &[(Style, CatalogTrack)]) -> Self {
        let mut index = Self {
            recordings: BTreeMap::new(),
            titles: BTreeMap::new(),
        };
        for (number, (_, track)) in catalog.iter().enumerate() {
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

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test stops at the first surprise")]

    use readsonance_library::{HeardTrack, TagGroup};
    use readsonance_music::vocabulary::{Function, Mood, Vocals};
    use readsonance_music::{TrackTags, guess};

    use super::*;
    use crate::TagsSummary;

    const CATALOG: &str = r#"{"id":"aaaaaaaaaaaa","musicbrainz":"4ffe6e4f-2e78-48e2-8124-b0f442021b63","title":"Quiet Town","artist":"Somebody","work":"The Long Road","links":[{"youtube":"AAAAAAAAAAA"}],"claims":{"assistant":{"tags":{"mood":0.5,"settings":{"town":1.0},"functions":{"rest":1.0}},"vocals":"none"}}}
{"id":"bbbbbbbbbbbb","title":"Quiet Town","artist":"Another","work":"The Short Road","links":[{"youtube":"BBBBBBBBBBB"}],"claims":{"assistant":{"tags":{"mood":0.1},"vocals":"none"}}}"#;

    fn catalog() -> Vec<(Style, CatalogTrack)> {
        let tracks = readsonance_music::catalog::read_catalog(CATALOG).unwrap();
        tracks
            .into_iter()
            .map(|track| (Style::Game, track))
            .collect()
    }

    fn id(name: &str) -> TrackId {
        format!("{name:0<12}").try_into().unwrap()
    }

    fn file(name: &str, number: i64, title: &str, album: &str) -> LocalTrack {
        LocalTrack {
            id: id(name),
            title: title.to_owned(),
            artist: None,
            album: Some(album.to_owned()),
            number: None,
            recording: None,
            seconds: Some(100.0),
            files: vec![number],
            words: guess(title, [album]),
            heard: None,
        }
    }

    fn heard(mood: f32) -> HeardTrack {
        let tags = Tags {
            mood: Some(Mood::clamped(mood)),
            ..Tags::default()
        };
        HeardTrack {
            tags: TrackTags {
                tags,
                instruments: BTreeSet::new(),
                vocals: Vocals::None,
            },
            volume: -12.0,
            peak: Some(60.0),
        }
    }

    fn pool(local: Vec<LocalTrack>) -> Pool {
        Pool::new(&catalog(), local, &BTreeMap::new())
    }

    #[test]
    fn a_file_joins_the_one_track_with_its_title_and_work() {
        let pool = pool(vec![file("mine", 7, "Quiet town", "The Long Road OST")]);
        assert_eq!(pool.tracks().len(), 2);
        let track = pool.track(&id("mine")).unwrap();
        assert_eq!(track.track.id, id("aaaaaaaaaaaa"));
        assert_eq!(track.also, [id("mine")]);
        assert_eq!(track.track.sources.len(), 2);
        assert!(track.track.sources.contains(&Source::File(FileId(7))));
    }

    #[test]
    fn a_file_that_is_not_clearly_the_same_stays_alone() {
        let mut both = file("both", 1, "Quiet Town", "The Long Road");
        both.artist = Some("Another".to_owned());
        let other = file("other", 2, "Quiet Town", "The Long Road 2");
        let pool = pool(vec![both, other]);
        assert_eq!(pool.tracks().len(), 4);
        assert_eq!(pool.track(&id("both")).unwrap().track.id, id("both"));
    }

    #[test]
    fn the_recording_is_enough() {
        let mut track = file("mine", 1, "Another title", "Another album");
        track.recording = Some("4FFE6E4F-2E78-48E2-8124-B0F442021B63".to_owned());
        assert_eq!(pool(vec![track]).tracks().len(), 2);
    }

    #[test]
    fn the_most_trusted_origin_wins_in_each_part() {
        let mut track = file("mine", 7, "Quiet Town", "The Long Road");
        track.heard = Some(heard(-0.4));
        let by_sound = pool(vec![track.clone()]);
        let known = by_sound.track(&id("mine")).unwrap();
        assert_eq!(known.tags_from, Some(TagsFrom::Sound));
        assert_eq!(known.track.tags.mood, Some(Mood::clamped(-0.4)));
        // The sound does not say what the track is for, and the catalog does.
        assert_eq!(known.track.tags.main_function(), Some(Function::Rest));
        assert_eq!(by_sound.volume(FileId(7)), Some(-12.0));

        // The person corrected the track before the catalog had it.
        let mut choices = TrackChoices {
            blocked: true,
            style: Some(Style::Ambient),
            ..TrackChoices::default()
        };
        choices.claims.tags.mood = Some(Mood::clamped(0.9));
        let pool = Pool::new(&catalog(), vec![track], &[(id("mine"), choices)].into());
        let known = pool.track(&id("aaaaaaaaaaaa")).unwrap();
        assert_eq!(known.tags_from, Some(TagsFrom::Person));
        assert_eq!(known.track.tags.mood, Some(Mood::clamped(0.9)));
        assert_eq!(known.track.style, Some(Style::Ambient));
        assert!(pool.is_blocked(&id("mine")));
    }

    #[test]
    fn a_person_can_say_that_no_place_fits() {
        let track = file("mine", 7, "Quiet Town", "The Long Road");
        let choices = TrackChoices {
            empty: [TagGroup::Settings].into(),
            ..TrackChoices::default()
        };
        let pool = Pool::new(&catalog(), vec![track], &[(id("mine"), choices)].into());
        let known = pool.track(&id("mine")).unwrap();
        assert!(known.track.tags.settings.is_empty());
        assert_eq!(known.track.tags.main_function(), Some(Function::Rest));

        let summary = TagsSummary::of(&[known]);
        assert!(summary.settings.chosen && summary.settings.value.is_empty());
        assert!(!summary.functions.chosen);
        assert_eq!(summary.functions.value, [Function::Rest].into());
    }

    #[test]
    fn an_album_shows_what_its_tracks_have_in_common() {
        let mut tracks = vec![
            file("one", 1, "Boss Battle", "Some Game Original Soundtrack"),
            file("two", 2, "Prelude", "Some Game Original Soundtrack"),
        ];
        for (track, mood) in tracks.iter_mut().zip([-0.8, -0.2]) {
            track.heard = Some(heard(mood));
        }
        let mut choices = TrackChoices::default();
        choices.claims.tags.mood = Some(Mood::clamped(-0.8));
        let pool = Pool::new(&[], tracks, &[(id("one"), choices)].into());
        let summary = TagsSummary::of(&pool.tracks().collect::<Vec<_>>());
        assert_eq!(summary.mood.value, Some(Mood::clamped(-0.5)));
        assert!(!summary.mood.chosen, "the person said it about one of them");
        assert_eq!(summary.style.value, Some(Style::Game));
        assert_eq!(summary.vocals.value, Some(Vocals::None));
        assert_eq!(TagsSummary::of(&[]).vocals.value, None);
    }
    #[test]
    fn a_file_without_an_analysis_has_what_its_words_say() {
        let tracks = vec![
            file("battle", 1, "Boss Battle", "Some Game Original Soundtrack"),
            file("silent", 2, "Untitled", "Some folder"),
        ];
        let pool = pool(tracks);
        let battle = pool.track(&id("battle")).unwrap();
        assert_eq!(battle.track.vocals, Some(Vocals::None));
        assert_eq!(battle.tags_from, Some(TagsFrom::Words));
        assert_eq!(battle.track.style, Some(Style::Game));
        let silent = pool.track(&id("silent")).unwrap();
        assert_eq!((silent.track.vocals, silent.tags_from), (None, None));
    }
}
