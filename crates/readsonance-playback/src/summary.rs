use std::collections::{BTreeMap, BTreeSet};

use readsonance_library::TagGroup;
use readsonance_music::vocabulary::{Amount, Color, Function, Mood, Setting, Style, Vocals};
use serde::Serialize;

use crate::pool::PoolTrack;

/// The tags of one track, or what the tracks of an album have in common, so that a person can
/// correct them.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TagsSummary {
    /// From dark to bright. The middle of the tracks.
    pub mood: Part<Option<Mood>>,
    /// From still to full of action. The middle of the tracks.
    pub energy: Part<Option<Amount>>,
    /// From safe to threatening. The middle of the tracks.
    pub tension: Part<Option<Amount>>,
    /// What at least half of the tracks fit.
    pub functions: Part<BTreeSet<Function>>,
    /// The places that at least half of the tracks fit.
    pub settings: Part<BTreeSet<Setting>>,
    /// The periods and cultures that at least half of the tracks fit.
    pub colors: Part<BTreeSet<Color>>,
    /// How they use voices, when it is the same in all.
    pub vocals: Part<Option<Vocals>>,
    /// Where they come from, when it is the same in all.
    pub style: Part<Option<Style>>,
    /// Whether none of them ever plays.
    pub blocked: bool,
}

/// One dimension.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Part<Value> {
    /// What counts now.
    pub value: Value,
    /// Whether the person said it about every track.
    pub chosen: bool,
}

impl TagsSummary {
    /// Joins the tags of some tracks.
    pub fn of(tracks: &[&PoolTrack]) -> Self {
        let said = |is_said: fn(&PoolTrack) -> bool| {
            !tracks.is_empty() && tracks.iter().all(|track| is_said(track))
        };
        Self {
            mood: Part {
                value: middle(tracks, |track| track.track.tags.mood.map(Mood::get))
                    .map(Mood::clamped),
                chosen: said(|track| track.said.claims.tags.mood.is_some()),
            },
            energy: Part {
                value: middle(tracks, |track| track.track.tags.energy.map(Amount::get))
                    .map(Amount::clamped),
                chosen: said(|track| track.said.claims.tags.energy.is_some()),
            },
            tension: Part {
                value: middle(tracks, |track| track.track.tags.tension.map(Amount::get))
                    .map(Amount::clamped),
                chosen: said(|track| track.said.claims.tags.tension.is_some()),
            },
            functions: Part {
                value: usual(tracks, |track| &track.track.tags.functions),
                chosen: said(|track| track.said.says(TagGroup::Functions)),
            },
            settings: Part {
                value: usual(tracks, |track| &track.track.tags.settings),
                chosen: said(|track| track.said.says(TagGroup::Settings)),
            },
            colors: Part {
                value: usual(tracks, |track| &track.track.tags.colors),
                chosen: said(|track| track.said.says(TagGroup::Colors)),
            },
            vocals: Part {
                value: same(tracks, |track| track.track.vocals),
                chosen: said(|track| track.said.claims.vocals.is_some()),
            },
            style: Part {
                value: same(tracks, |track| track.track.style),
                chosen: said(|track| track.said.style.is_some()),
            },
            blocked: said(|track| track.said.blocked),
        }
    }
}

fn middle(tracks: &[&PoolTrack], read: impl Fn(&PoolTrack) -> Option<f32>) -> Option<f32> {
    let known: Vec<f32> = tracks.iter().filter_map(|track| read(track)).collect();
    (!known.is_empty()).then(|| known.iter().sum::<f32>() / known.len() as f32)
}

fn usual<Tag: Copy + Ord>(
    tracks: &[&PoolTrack],
    read: impl Fn(&PoolTrack) -> &BTreeMap<Tag, Amount>,
) -> BTreeSet<Tag> {
    let mut counts = BTreeMap::<Tag, usize>::new();
    for tag in tracks.iter().flat_map(|track| read(track).keys()) {
        *counts.entry(*tag).or_default() += 1;
    }
    counts
        .into_iter()
        .filter(|(_, count)| count * 2 >= tracks.len())
        .map(|(tag, _)| tag)
        .collect()
}

fn same<Value: PartialEq>(
    tracks: &[&PoolTrack],
    read: impl Fn(&PoolTrack) -> Option<Value>,
) -> Option<Value> {
    let mut values = tracks.iter().map(|track| read(track));
    let first = values.next()??;
    values
        .all(|value| value.as_ref() == Some(&first))
        .then_some(first)
}
