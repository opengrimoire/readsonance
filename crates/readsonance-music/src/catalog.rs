//! The catalog: small files with the names, the links and the tags of tracks, without audio.
//!
//! A file has one track per line, in JSON. The files can come from other people, so every line is
//! checked and has limits.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::vocabulary::{Instrument, Style, Tags, Vocals};

/// The most bytes in one line.
const LONGEST_LINE: usize = 4096;
/// The most tracks in one file.
const MOST_TRACKS: usize = 200_000;
/// The most characters in a title, an artist or a work.
const LONGEST_NAME: usize = 300;
/// The most links of one track.
const MOST_LINKS: usize = 16;

/// A text does not have the form that its type needs.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
#[error("this is not a valid {kind}")]
pub struct FormError {
    pub(crate) kind: &'static str,
}

macro_rules! checked_text {
    ($(#[$meta:meta])* $name:ident, $kind:literal, $check:expr) => {
        $(#[$meta])*
        #[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(String);

        impl $name {
            /// The text.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl TryFrom<String> for $name {
            type Error = $crate::catalog::FormError;

            fn try_from(text: String) -> Result<Self, Self::Error> {
                let check: fn(&str) -> bool = $check;
                if check(&text) { Ok(Self(text)) } else { Err($crate::catalog::FormError { kind: $kind }) }
            }
        }

        impl From<$name> for String {
            fn from(checked: $name) -> Self {
                checked.0
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str(&self.0)
            }
        }
    };
}

pub(crate) use checked_text;

checked_text! {
    /// The ID of a track in Readsonance: 12 lowercase letters or digits. It never changes.
    TrackId, "track ID", |text| {
        text.len() == 12 && text.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
    }
}

checked_text! {
    /// The ID of a recording in MusicBrainz.
    RecordingId, "MusicBrainz ID", |text| {
        text.len() == 36
            && text.bytes().enumerate().all(|(index, byte)| match index {
                8 | 13 | 18 | 23 => byte == b'-',
                _ => byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte),
            })
    }
}

checked_text! {
    /// The international code of a recording.
    Isrc, "ISRC", |text| {
        text.len() == 12
            && text.bytes().enumerate().all(|(index, byte)| match index {
                0..2 => byte.is_ascii_uppercase(),
                2..5 => byte.is_ascii_uppercase() || byte.is_ascii_digit(),
                _ => byte.is_ascii_digit(),
            })
    }
}

checked_text! {
    /// The ID of a video of YouTube. An ID and not an address, so a file cannot open another site.
    VideoId, "video ID", |text| {
        text.len() == 11
            && text.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    }
}

checked_text! {
    /// A title, an artist or a work.
    Name, "name", |text| {
        !text.trim().is_empty()
            && text.chars().count() <= LONGEST_NAME
            && !text.chars().any(char::is_control)
    }
}

impl TrackId {
    /// The ID of a video that a person added. Every device gives the same one.
    pub fn of_video(video: &VideoId) -> Self {
        let hash = Sha256::digest(format!("youtube:{video}"));
        Self(
            hash.iter()
                .take(6)
                .map(|byte| format!("{byte:02x}"))
                .collect(),
        )
    }
}

impl Name {
    /// Makes a name from any text, without line breaks and other marks, and cut at the limit.
    pub fn cleaned(text: &str) -> Option<Self> {
        let mut clean = String::new();
        let words = text
            .split(|character: char| character.is_whitespace() || character.is_control())
            .filter(|word| !word.is_empty());
        for word in words {
            if !clean.is_empty() {
                clean.push(' ');
            }
            clean.push_str(word);
        }
        if let Some((end, _)) = clean.char_indices().nth(LONGEST_NAME) {
            clean.truncate(end);
        }
        Self::try_from(clean).ok()
    }
}

/// A place where a track can be played.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Link {
    /// A video of YouTube.
    Youtube(VideoId),
}

/// Who says that a tag is right, from the most to the least trusted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    /// A person who knows the track.
    Person,
    /// The analysis of the sound.
    Analysis,
    /// The general knowledge of a model that did not hear the track. It is provisional.
    Assistant,
}

/// What one origin says about a track. Everything that it does not say is unknown.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Claims {
    /// The tags that a scene also has.
    #[serde(default)]
    pub tags: Tags,
    /// Instruments that stand out.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub instruments: BTreeSet<Instrument>,
    /// How the track uses voices.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vocals: Option<Vocals>,
}

impl Claims {
    /// Takes the dimensions that this one does not say from a less trusted one.
    pub fn fill_from(&mut self, other: &Self) {
        let (tags, more) = (&mut self.tags, &other.tags);
        tags.mood = tags.mood.or(more.mood);
        tags.energy = tags.energy.or(more.energy);
        tags.tension = tags.tension.or(more.tension);
        if tags.functions.is_empty() {
            tags.functions.clone_from(&more.functions);
        }
        if tags.settings.is_empty() {
            tags.settings.clone_from(&more.settings);
        }
        if tags.colors.is_empty() {
            tags.colors.clone_from(&more.colors);
        }
        if self.instruments.is_empty() {
            self.instruments.clone_from(&other.instruments);
        }
        self.vocals = self.vocals.or(other.vocals);
    }
}

/// One line of the catalog.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogTrack {
    /// The ID in Readsonance.
    pub id: TrackId,
    /// The recording in MusicBrainz, when somebody found it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub musicbrainz: Option<RecordingId>,
    /// The international code of the recording, when somebody found it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub isrc: Option<Isrc>,
    /// The title.
    pub title: Name,
    /// Who made it.
    pub artist: Name,
    /// The game, the series or the film. A track that was made for nothing else has no work.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work: Option<Name>,
    /// Where it can be played.
    pub links: Vec<Link>,
    /// What each origin says.
    pub claims: BTreeMap<Origin, Claims>,
}

impl CatalogTrack {
    /// What is known about the track. For each dimension, the most trusted origin wins.
    pub fn known(&self) -> Claims {
        let mut known = Claims::default();
        for claims in self.claims.values() {
            known.fill_from(claims);
        }
        known
    }
}

/// A file of the catalog is not valid.
#[derive(Debug, Error)]
#[error("line {line}: {problem}")]
pub struct CatalogError {
    /// The line, from 1.
    pub line: usize,
    /// What is wrong.
    pub problem: CatalogProblem,
}

/// What is wrong with a line of the catalog.
#[derive(Debug, Error)]
pub enum CatalogProblem {
    /// The line is longer than the limit.
    #[error("it has more than {LONGEST_LINE} bytes")]
    TooLong,
    /// The file has more tracks than the limit.
    #[error("the file has more than {MOST_TRACKS} tracks")]
    TooManyTracks,
    /// The line is not a track.
    #[error(transparent)]
    Form(#[from] serde_json::Error),
    /// The track has no link, or too many.
    #[error("it needs from 1 to {MOST_LINKS} links")]
    Links,
    /// No origin says anything about the track.
    #[error("it has no tags")]
    NoClaims,
    /// Another line has the same ID.
    #[error("the ID {0} is already used")]
    RepeatedId(TrackId),
    /// Another line has the same link.
    #[error("the link {0:?} is already used")]
    RepeatedLink(Link),
}

/// Reads a file of the catalog.
///
/// # Errors
///
/// The first line that is not valid.
pub fn read_catalog(text: &str) -> Result<Vec<CatalogTrack>, CatalogError> {
    let mut tracks = Vec::new();
    let mut ids = BTreeSet::new();
    let mut links = BTreeSet::new();
    for (index, line) in text.lines().enumerate() {
        let track = read_line(line, tracks.len(), &mut ids, &mut links).map_err(|problem| {
            CatalogError {
                line: index + 1,
                problem,
            }
        })?;
        tracks.push(track);
    }
    Ok(tracks)
}

/// The tracks that come with the app, with the style of each one.
///
/// # Errors
///
/// A file of the catalog is not valid. The tests check them, so this does not happen in a release.
pub fn starter() -> Result<Vec<(Style, CatalogTrack)>, CatalogError> {
    let files = [
        (Style::Game, include_str!("../../../catalog/games.jsonl")),
        (Style::Anime, include_str!("../../../catalog/anime.jsonl")),
        (
            Style::Ambient,
            include_str!("../../../catalog/ambient.jsonl"),
        ),
    ];
    let mut tracks = Vec::new();
    for (style, text) in files {
        tracks.extend(read_catalog(text)?.into_iter().map(|track| (style, track)));
    }
    Ok(tracks)
}

fn read_line(
    line: &str,
    count: usize,
    ids: &mut BTreeSet<TrackId>,
    links: &mut BTreeSet<Link>,
) -> Result<CatalogTrack, CatalogProblem> {
    if count == MOST_TRACKS {
        return Err(CatalogProblem::TooManyTracks);
    }
    if line.len() > LONGEST_LINE {
        return Err(CatalogProblem::TooLong);
    }
    let track: CatalogTrack = serde_json::from_str(line)?;
    if track.links.is_empty() || track.links.len() > MOST_LINKS {
        return Err(CatalogProblem::Links);
    }
    if track.claims.is_empty() {
        return Err(CatalogProblem::NoClaims);
    }
    if !ids.insert(track.id.clone()) {
        return Err(CatalogProblem::RepeatedId(track.id));
    }
    for link in &track.links {
        if !links.insert(link.clone()) {
            return Err(CatalogProblem::RepeatedLink(link.clone()));
        }
    }
    Ok(track)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vocabulary::{Function, Mood, TagList};

    const LEAST_PER_FUNCTION: usize = 5;

    const LINE: &str = r#"{"id":"abcdefgh2345","title":"A title","artist":"Somebody","links":[{"youtube":"AAAAAAAAAAA"}],"claims":{"assistant":{"tags":{"mood":0.5,"functions":{"rest":1.0}},"vocals":"none"}}}"#;

    fn problem(text: &str) -> String {
        read_catalog(text).unwrap_err().to_string()
    }

    /// The files in `catalog/` at the root of the repository.
    fn every_file() -> Vec<CatalogTrack> {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../catalog");
        let mut text = String::new();
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path
                .extension()
                .is_some_and(|extension| extension == "jsonl")
            {
                text += &std::fs::read_to_string(path).unwrap();
            }
        }
        read_catalog(&text).unwrap()
    }

    #[test]
    fn the_starter_catalog_covers_every_function() {
        let tracks = every_file();
        assert_eq!(starter().unwrap().len(), tracks.len());
        for function in Function::ALL {
            let count = tracks
                .iter()
                .filter(|track| track.known().tags.functions.contains_key(function))
                .count();
            assert!(count >= LEAST_PER_FUNCTION, "{}: {count}", function.name());
        }
    }

    #[test]
    fn a_line_survives_a_round_trip() {
        let tracks = read_catalog(LINE).unwrap();
        assert_eq!(serde_json::to_string(&tracks[0]).unwrap(), LINE);
    }

    #[test]
    fn a_person_wins_over_the_assistant_only_where_the_person_says_something() {
        let line = LINE.replace(
            r#""claims":{"#,
            r#""claims":{"person":{"tags":{"mood":-0.5}},"#,
        );
        let known = read_catalog(&line).unwrap()[0].known();
        assert_eq!(known.tags.mood, Some(Mood::clamped(-0.5)));
        assert_eq!(known.tags.main_function(), Some(Function::Rest));
        assert_eq!(known.vocals, Some(Vocals::None));
    }

    #[test]
    fn a_name_from_a_file_becomes_valid() {
        let cleaned = |text: &str| Name::cleaned(text).map(String::from);
        assert_eq!(cleaned(" A \n\u{0}title "), Some("A title".to_owned()));
        assert_eq!(cleaned("\u{0} "), None);
        let long = cleaned(&"é".repeat(LONGEST_NAME + 1)).unwrap();
        assert_eq!(long.chars().count(), LONGEST_NAME);
    }

    #[test]
    fn a_link_cannot_be_an_address() {
        let line = LINE.replace("AAAAAAAAAAA", "https://a.b");
        assert!(problem(&line).contains("not a valid video ID"));
    }

    #[test]
    fn bad_lines_say_where_they_are() {
        let other_id = LINE.replace("abcdefgh2345", "abcdefgh2346");
        for (line, expected) in [
            (
                LINE.to_owned(),
                "line 2: the ID abcdefgh2345 is already used",
            ),
            (other_id, "line 2: the link"),
            (LINE.replace("\"A title\"", "\" \""), "not a valid name"),
            (
                LINE.replace("\"A title\"", "\"A\\u0007\""),
                "not a valid name",
            ),
            (
                LINE.replace("\"mood\":0.5", "\"mood\":2"),
                "2 is not between -1 and 1",
            ),
            (
                LINE.replace("\"rest\"", "\"sleep\""),
                "unknown variant `sleep`",
            ),
            (
                LINE.replace(r#"[{"youtube":"AAAAAAAAAAA"}]"#, "[]"),
                "line 2: it needs from 1",
            ),
            ("x".repeat(LONGEST_LINE + 1), "line 2: it has more than"),
        ] {
            let found = problem(&format!("{LINE}\n{line}"));
            assert!(found.contains(expected), "{found}");
        }
    }
}
