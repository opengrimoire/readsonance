//! What the person sees of the scenes of a book and of their music.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use readsonance_book::Locator;
use readsonance_director::{BookPlan, Plan, Reason, ScenePlan};
use readsonance_music::TagCorrection;
use readsonance_music::TagPart;
use readsonance_music::catalog::TrackId;
use readsonance_music::name_key;
use readsonance_music::vocabulary::{Amount, Color, Function, Mood, Setting};
use serde::Serialize;

use crate::conductor::{CharacterSearch, Kept, TrackNames};
use crate::pool::Pool;
use crate::summary::Part;

/// The analysis gives many weak tags to a scene. A person sees only those with this weight, which
/// is about two or three for most scenes.
const LEAST_SHOWN: f32 = 0.3;
/// More tracks than this do not help a person to choose. They can search.
pub(crate) const MOST_TRACKS: usize = 50;

/// The scenes of the open book with their music, at one moment. Reading it takes some time in a
/// long book, so do it outside the task of the player.
#[derive(Clone, Debug)]
pub struct BookScenes {
    pub(crate) plan: Plan,
    pub(crate) pool: Arc<Pool>,
    /// The places of the names that the person joined.
    pub(crate) joins: Vec<(Locator, Locator)>,
    pub(crate) search: CharacterSearch,
}

/// One scene and its music.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SceneDetails {
    /// Where it starts.
    pub start: Locator,
    /// Where it ends.
    pub end: Locator,
    /// The section and the offset of a place inside it. A choice for the scene belongs there, so
    /// that it stays when a new analysis moves the borders a little.
    #[serde(skip)]
    pub middle: (u32, u32),
    /// Whether the person reads it now.
    pub is_here: bool,
    /// Its tags.
    pub tags: SceneTags,
    /// The track that the person chose for it.
    pub lock: Option<Kept>,
    /// What plays in it.
    pub track: Option<TrackNames>,
    /// Why it plays.
    pub reasons: Vec<Reason>,
    /// The character whose theme it is, when it plays for that reason.
    pub theme: Option<String>,
}

/// The tags of a scene, so that a person can correct them.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SceneTags {
    /// From dark to bright.
    pub mood: Part<Option<Mood>>,
    /// From still to full of action.
    pub energy: Part<Option<Amount>>,
    /// From safe to threatening.
    pub tension: Part<Option<Amount>>,
    /// What happens in it.
    pub functions: Part<BTreeSet<Function>>,
    /// Where it happens.
    pub settings: Part<BTreeSet<Setting>>,
    /// Its period or culture.
    pub colors: Part<BTreeSet<Color>>,
}

/// A track that the person can choose for a scene.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SceneTrack {
    /// The track.
    pub id: TrackId,
    /// Its names.
    #[serde(flatten)]
    pub names: TrackNames,
    /// Whether the app would choose it.
    pub fits: bool,
}

impl BookScenes {
    pub(crate) fn new(
        plan: Plan,
        pool: Arc<Pool>,
        joins: Vec<(Locator, Locator)>,
        search: CharacterSearch,
    ) -> Self {
        Self {
            plan,
            pool,
            joins,
            search,
        }
    }

    /// Every scene, without anything that tells the story in advance.
    pub fn all(&self) -> BookPlan {
        self.plan.scenes()
    }

    /// The scene that contains a place. Nothing, when it is ahead or not known.
    pub fn details(&self, place: Locator) -> Option<SceneDetails> {
        let scene = self.plan.scene(place)?;
        let tags = SceneTags::of(&scene);
        let (track, reasons) = scene.track.unzip();
        let reasons = reasons.unwrap_or_default();
        let is_theme = matches!(reasons.first(), Some(Reason::Theme(_)));
        let theme = track.as_ref().filter(|_| is_theme);
        let theme = theme.and_then(|track| self.plan.theme_name(track));
        Some(SceneDetails {
            start: scene.start,
            end: scene.end,
            middle: scene.middle,
            is_here: scene.is_here,
            tags,
            lock: scene.lock.map(|track| Kept::of(track, &self.pool)),
            track: track.and_then(|track| Some(self.pool.track(&track)?.into())),
            theme: theme.map(str::to_owned),
            reasons,
        })
    }

    /// The tracks with all words of a search in their names, the best first. Nothing, when the
    /// scene is ahead or not known.
    pub fn tracks(&self, place: Locator, query: &str) -> Option<Vec<SceneTrack>> {
        let search = Search::new(query);
        let tracks = self.plan.tracks(place)?.into_iter().filter_map(|planned| {
            let names = TrackNames::from(self.pool.track(planned.track)?);
            search.finds(&names).then(|| SceneTrack {
                id: planned.track.clone(),
                names,
                fits: planned.fits,
            })
        });
        Some(tracks.take(MOST_TRACKS).collect())
    }
}

/// The words that a person searches in the names of tracks.
pub(crate) struct Search(String);

impl Search {
    pub(crate) fn new(query: &str) -> Self {
        Self(name_key(query))
    }

    /// Whether all words are in the names. No words are in every name.
    pub(crate) fn finds(&self, names: &TrackNames) -> bool {
        let key = names.key();
        self.0.split(' ').all(|word| key.contains(word))
    }
}

impl SceneTags {
    fn of(scene: &ScenePlan<'_>) -> Self {
        let said = |part| {
            let mut parts = scene.said.iter().map(TagCorrection::part);
            parts.any(|said| said == part)
        };
        let tags = scene.tags;
        Self {
            mood: Part {
                value: tags.mood,
                chosen: said(TagPart::Mood),
            },
            energy: Part {
                value: tags.energy,
                chosen: said(TagPart::Energy),
            },
            tension: Part {
                value: tags.tension,
                chosen: said(TagPart::Tension),
            },
            functions: Part {
                value: clear(&tags.functions),
                chosen: said(TagPart::Functions),
            },
            settings: Part {
                value: clear(&tags.settings),
                chosen: said(TagPart::Settings),
            },
            colors: Part {
                value: clear(&tags.colors),
                chosen: said(TagPart::Colors),
            },
        }
    }
}

fn clear<Tag: Copy + Ord>(weights: &BTreeMap<Tag, Amount>) -> BTreeSet<Tag> {
    weights
        .iter()
        .filter(|(_, weight)| weight.get() >= LEAST_SHOWN)
        .map(|(tag, _)| *tag)
        .collect()
}
