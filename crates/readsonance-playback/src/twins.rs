//! Finds a track that probably has the same recording as a video, from the title of the video.

use std::collections::BTreeMap;

use readsonance_music::{name_key, soundtrack_name};

use crate::pool::{Pool, PoolTrack};

/// The most words of a title that count.
const MOST_WORDS: usize = 40;

/// The tracks of a pool by their titles.
pub struct Twins<'pool>(BTreeMap<String, Vec<&'pool PoolTrack>>);

impl<'pool> Twins<'pool> {
    /// Reads the titles of a pool.
    pub fn new(pool: &'pool Pool) -> Self {
        let mut titles = BTreeMap::<String, Vec<&PoolTrack>>::new();
        for track in pool
            .tracks()
            .filter(|track| !track.is_only_video() && !track.track.sources.is_empty())
        {
            titles
                .entry(name_key(&track.title))
                .or_default()
                .push(track);
        }
        Self(titles)
    }

    /// The only track whose title is in the title of a video, together with its artist or its
    /// album. A longer title wins, because "Battle" is also in "Boss battle".
    pub fn of(&self, title: &str) -> Option<&'pool PoolTrack> {
        let title = name_key(title);
        let words: Vec<&str> = title.split(' ').take(MOST_WORDS).collect();
        let whole = format!(" {title} ");
        let has = |name: String| !name.is_empty() && whole.contains(&format!(" {name} "));
        let is_same = |track: &&PoolTrack| {
            track
                .artist
                .as_deref()
                .is_some_and(|name| has(name_key(name)))
                || track
                    .album
                    .as_deref()
                    .is_some_and(|name| has(soundtrack_name(name)))
        };
        for length in (1..=words.len()).rev() {
            let mut found = words
                .windows(length)
                .filter_map(|part| self.0.get(&part.join(" ")))
                .flatten()
                .copied()
                .filter(is_same);
            if let Some(first) = found.next() {
                let is_only = found.all(|other| other.track.id == first.track.id);
                return is_only.then_some(first);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test stops at the first surprise")]

    use readsonance_library::LocalTrack;
    use readsonance_music::Guess;

    use super::*;

    fn pool(tracks: &[(&str, &str, &str)]) -> Pool {
        let local = tracks
            .iter()
            .enumerate()
            .map(|(number, (title, artist, album))| LocalTrack {
                id: format!("{number:012}").try_into().unwrap(),
                others: Vec::new(),
                title: (*title).to_owned(),
                artist: Some((*artist).to_owned()),
                album: Some((*album).to_owned()),
                number: None,
                recording: None,
                seconds: None,
                files: vec![0],
                words: Guess::default(),
                heard: None,
            });
        Pool::new(&[], local.collect(), vec![], &BTreeMap::new())
    }

    #[test]
    fn a_video_names_the_track_and_its_artist_or_album() {
        let pool = pool(&[
            ("Battle", "Ana Ruiz", "The Long Road (Original Soundtrack)"),
            (
                "Boss Battle",
                "Ana Ruiz",
                "The Long Road (Original Soundtrack)",
            ),
            ("Quiet Town", "Ana Ruiz", "Song of the Deep OST"),
        ]);
        let twins = Twins::new(&pool);
        let title = |video: &str| twins.of(video).map(|track| track.title.as_str());
        assert_eq!(
            title("The Long Road OST - Boss Battle [HQ]"),
            Some("Boss Battle")
        );
        assert_eq!(title("Song of the Deep: quiet town"), Some("Quiet Town"));
        assert_eq!(title("Quiet town, Ana Ruíz (1 hour)"), Some("Quiet Town"));
        // A title alone can be of anybody.
        assert_eq!(title("Boss Battle"), None);
        assert_eq!(title("The Long Road trailer"), None);
        assert_eq!(title(""), None);
    }

    #[test]
    fn two_tracks_that_match_are_no_answer() {
        let pool = pool(&[
            ("Quiet Town", "Ana Ruiz", "The Long Road"),
            ("Quiet Town", "Ana Ruiz", "Live"),
        ]);
        assert!(Twins::new(&pool).of("Ana Ruiz: Quiet Town").is_none());
    }
}
