//! Gives each main character a small family of tracks.
//!
//! A family comes from one soundtrack and has a track for each side of the character that the book
//! shows, so the theme follows the scene. No two characters share a track.

use std::collections::BTreeMap;

use readsonance_music::catalog::{Name, TrackId};
use readsonance_music::vocabulary::{Amount, Mood, Tags};
use readsonance_scenes::{Place, character_at};
use serde::{Deserialize, Serialize};

use crate::choice::{Moment, rank};
use crate::cues::Cues;
use crate::track::{ThemeChoice, Track};
use crate::{Config, fit};

/// From this tension on, a scene or a track is tense.
const TENSE: f32 = 0.5;
/// Below this mood, it is sad.
const SAD: f32 = -0.1;
/// From this energy on, it is lively.
const LIVELY: f32 = 0.5;
/// How many scenes of the book are enough to see whether it has music for them.
const MOST_SCENES: usize = 100;
/// The part of the scenes that can keep fewer tracks than they should.
const MOST_POOR: f32 = 0.1;

/// One side of a theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Version {
    /// Still and without a threat.
    Calm,
    /// Bright and with energy.
    Lively,
    /// Under a threat.
    Tense,
    /// Dark and without a threat.
    Sad,
}

impl Version {
    /// The side that some tags show.
    pub fn of(tags: &Tags) -> Self {
        let energy = tags.energy.map_or(0.0, Amount::get);
        // Without a known tension, a dark track with much energy is a threat.
        let mood = tags.mood.map_or(0.0, Mood::get);
        let guess = if mood < SAD { energy } else { 0.0 };
        if tags.tension.map_or(guess, Amount::get) >= TENSE {
            Self::Tense
        } else if mood < SAD {
            Self::Sad
        } else if energy >= LIVELY {
            Self::Lively
        } else {
            Self::Calm
        }
    }
}

/// Where a theme comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// The person chose its tracks.
    Chosen,
    /// The app suggested it, and the person heard it, so it stays.
    Heard,
    /// The app suggests it. It can still change.
    Suggested,
}

/// The music of a character.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Theme {
    /// The number of the character in the list of the book.
    pub character: usize,
    /// Its tracks.
    pub tracks: Vec<TrackId>,
    /// Tracks of the same soundtrack that play for them, when none of them can play here.
    pub stand_ins: Vec<TrackId>,
    /// Where it comes from.
    pub origin: Origin,
}

/// The themes of a book.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Themes {
    pub list: Vec<Theme>,
    /// The character of each track.
    owners: BTreeMap<TrackId, usize>,
}

impl Themes {
    /// Adds a theme. A track stays with the character who had it before.
    fn add(&mut self, mut theme: Theme) {
        // Two tracks that the person joined are one, so a theme can name it twice.
        for tracks in [&mut theme.tracks, &mut theme.stand_ins] {
            tracks.retain(|track| {
                let is_free = self.owner(track).is_none();
                if is_free {
                    self.owners.insert(track.clone(), theme.character);
                }
                is_free
            });
        }
        self.list.push(theme);
    }

    /// The character whose theme has this track.
    pub fn owner(&self, track: &TrackId) -> Option<usize> {
        self.owners.get(track).copied()
    }

    /// The theme of a character.
    pub fn of(&self, character: usize) -> Option<&Theme> {
        self.list.iter().find(|theme| theme.character == character)
    }

    /// Takes the themes that are decided already, and suggests the missing ones.
    ///
    /// The first tracks are the ones that can play, and `all` has the others too. The most
    /// important character chooses first. A small library gives fewer themes, because the other
    /// scenes need music too. The person can choose any number of themes, but the app only adds its
    /// own until there are enough.
    pub fn new<'a>(
        cues: &Cues,
        tracks: &[&Track],
        all: &BTreeMap<TrackId, Track>,
        choices: &[(Place, ThemeChoice)],
        heard: impl Iterator<Item = &'a (Place, Vec<TrackId>)>,
        config: &Config,
    ) -> Self {
        let mut themes = Self::default();
        let mut chosen = Vec::<(usize, &ThemeChoice)>::new();
        for (place, choice) in choices {
            if let Some(character) = character_at(&cues.characters, *place)
                && chosen.iter().all(|(other, _)| *other != character)
            {
                chosen.push((character, choice));
            }
        }
        chosen.retain(|(_, choice)| **choice != ThemeChoice::Automatic);
        let is_chosen = |character| chosen.iter().any(|(other, _)| *other == character);
        let has_source = |id: &TrackId| all.get(id).is_some_and(|track| !track.sources.is_empty());
        let stand_ins = |character, own: &[TrackId]| {
            if tracks.iter().any(|track| own.contains(&track.id)) {
                return Vec::new();
            }
            let known = own.iter().filter_map(|id| all.get(id));
            let names: Vec<&Name> = known
                .filter_map(|track| track.soundtrack.as_ref())
                .collect();
            let same: Vec<&Track> = tracks
                .iter()
                .filter(|track| {
                    track
                        .soundtrack
                        .as_ref()
                        .is_some_and(|name| names.contains(&name))
                })
                .copied()
                .collect();
            let most = config.theme_tracks.1;
            let family = Portrait::new(cues, character)
                .map(|portrait| portrait.family(&same, most, config))
                .unwrap_or_default();
            family.iter().map(|track| track.id.clone()).collect()
        };
        for (character, choice) in &chosen {
            if let ThemeChoice::Tracks(own) = choice {
                themes.add(Theme {
                    character: *character,
                    tracks: own.clone(),
                    stand_ins: stand_ins(*character, own),
                    origin: Origin::Chosen,
                });
            }
        }
        for (place, own) in heard {
            if themes.list.len() < config.most_themes
                && let Some(character) = character_at(&cues.characters, *place)
                && !is_chosen(character)
                && themes.of(character).is_none()
            {
                let stand_ins = stand_ins(character, own);
                // Music that this device does not have gives its place to a new theme.
                if stand_ins.is_empty() && !own.iter().any(has_source) {
                    continue;
                }
                themes.add(Theme {
                    character,
                    tracks: own.clone(),
                    stand_ins,
                    origin: Origin::Heard,
                });
            }
        }

        let mut soundtracks = BTreeMap::<&Name, Vec<&Track>>::new();
        for track in tracks {
            if let Some(name) = &track.soundtrack {
                soundtracks.entry(name).or_default().push(track);
            }
        }
        let (least, most) = config.theme_tracks;
        // A soundtrack belongs to one character, so that nobody confuses them.
        soundtracks.retain(|_, tracks| {
            tracks.len() >= least && tracks.iter().all(|track| themes.owner(&track.id).is_none())
        });
        let by_id: BTreeMap<&TrackId, &Tags> = tracks
            .iter()
            .map(|track| (&track.id, &track.tags))
            .collect();
        let mut others: Vec<Tags> = themes
            .list
            .iter()
            .map(|theme| {
                let known = theme.tracks.iter().filter_map(|track| by_id.get(track));
                mean(known.map(|tags| (*tags, 1.0)))
            })
            .collect();
        let book = mean(cues.list.iter().map(|cue| (&cue.scene.tags, cue.weight())));
        let free = tracks
            .iter()
            .filter(|track| themes.owner(&track.id).is_none());
        let mut room = Room::new(cues, free.copied(), config);
        for character in 0..cues.characters.len() {
            if themes.list.len() >= config.most_themes {
                break;
            }
            if is_chosen(character) || themes.of(character).is_some() {
                continue;
            }
            let Some(portrait) = Portrait::new(cues, character) else {
                continue;
            };
            let mut families: Vec<_> = soundtracks
                .iter()
                .filter_map(|(name, tracks)| {
                    let family = portrait.family(tracks, most, config);
                    if family.len() < least {
                        return None;
                    }
                    let score = portrait.score(&family, &book, &others, config);
                    Some((score, *name, family))
                })
                .collect();
            families.sort_by(|left, right| right.0.total_cmp(&left.0));
            let best = families
                .into_iter()
                .find(|(_, _, family)| room.has_place_for(family));
            let Some((_, name, family)) = best else {
                continue;
            };
            soundtracks.remove(name);
            room.take(&family);
            others.push(mean(family.iter().map(|track| (&track.tags, 1.0))));
            themes.add(Theme {
                character,
                tracks: family.iter().map(|track| track.id.clone()).collect(),
                stand_ins: Vec::new(),
                origin: Origin::Suggested,
            });
        }
        themes
    }
}

/// How many tracks the scenes of the book have, without the ones of themes.
struct Room<'a> {
    /// Some scenes, and how many tracks fit each one. The count stops when there are enough.
    scenes: Vec<(&'a Tags, usize)>,
    config: &'a Config,
}

impl<'a> Room<'a> {
    fn new<'t>(
        cues: &'a Cues,
        tracks: impl Iterator<Item = &'t Track> + Clone,
        config: &'a Config,
    ) -> Self {
        let enough = config.theme_spare + config.most_themes * config.theme_tracks.1;
        let step = cues.list.len().div_ceil(MOST_SCENES).max(1);
        let scenes = cues.list.iter().step_by(step).map(|cue| {
            let tags = &cue.scene.tags;
            let fitting = tracks.clone().filter(|track| fits(tags, track, config));
            (tags, fitting.take(enough).count())
        });
        Self {
            scenes: scenes.collect(),
            config,
        }
    }

    /// Whether the scenes keep enough tracks without a family. A few scenes can have
    /// fewer, but at least one.
    fn has_place_for(&self, family: &[&Track]) -> bool {
        let mut poor = 0;
        for (tags, count) in &self.scenes {
            let taken = self.taken(tags, family);
            if taken > 0 && *count <= taken {
                return false;
            }
            poor += usize::from(taken > 0 && *count < taken + self.config.theme_spare);
        }
        poor as f32 <= self.scenes.len() as f32 * MOST_POOR
    }

    fn take(&mut self, family: &[&Track]) {
        for index in 0..self.scenes.len() {
            let (tags, count) = self.scenes[index];
            self.scenes[index].1 = count.saturating_sub(self.taken(tags, family));
        }
    }

    fn taken(&self, tags: &Tags, family: &[&Track]) -> usize {
        let fitting = family.iter().filter(|track| fits(tags, track, self.config));
        fitting.count()
    }
}

/// How the book shows a character in the scenes that they lead.
struct Portrait {
    /// Each side that the scenes show, with its share, the most usual first.
    sides: Vec<(f32, Tags)>,
    whole: Tags,
}

impl Portrait {
    /// Nothing, when the character leads fewer than two scenes. A theme needs somebody who returns.
    fn new(cues: &Cues, character: usize) -> Option<Self> {
        let led = || {
            cues.list
                .iter()
                .filter(move |cue| cue.leader == Some(character))
                .map(|cue| (&cue.scene.tags, cue.weight()))
        };
        if led().count() < 2 {
            return None;
        }
        let total: f32 = led().map(|(_, weight)| weight).sum();
        let mut groups = BTreeMap::<Version, Vec<(&Tags, f32)>>::new();
        for (tags, weight) in led() {
            groups
                .entry(Version::of(tags))
                .or_default()
                .push((tags, weight));
        }
        let mut sides: Vec<(f32, Tags)> = groups
            .into_values()
            .map(|scenes| {
                let share: f32 = scenes.iter().map(|(_, weight)| weight).sum();
                (share / total, mean(scenes.into_iter()))
            })
            .collect();
        sides.sort_by(|left, right| right.0.total_cmp(&left.0));
        Some(Self {
            sides,
            whole: mean(led()),
        })
    }

    /// The best track for each side, and then the next best ones, until there are enough. All of
    /// them fit some scenes of the character.
    fn family<'t>(&self, tracks: &[&'t Track], most: usize, config: &Config) -> Vec<&'t Track> {
        let mut found: Vec<&Track> = Vec::new();
        let mut take = |sides: &[(f32, Tags)]| {
            let best = tracks
                .iter()
                .filter(|track| found.len() < most && found.iter().all(|old| old.id != track.id))
                .map(|track| {
                    let ranks = sides.iter().map(|(_, side)| rank_of(side, track, config));
                    (ranks.fold(f32::MIN, f32::max), *track)
                })
                .filter(|(rank, _)| *rank >= config.least_rank)
                .max_by(|left, right| left.0.total_cmp(&right.0));
            if let Some((_, track)) = best {
                found.push(track);
            }
        };
        for side in &self.sides {
            take(std::slice::from_ref(side));
        }
        for _ in self.sides.len()..most {
            take(&self.sides);
        }
        found
    }

    /// How well a family serves the character: every side has music, the music says more about them
    /// than about the whole book, and it is unlike the other themes.
    fn score(&self, family: &[&Track], book: &Tags, others: &[Tags], config: &Config) -> f32 {
        let served: f32 = self
            .sides
            .iter()
            .map(|(share, side)| {
                let ranks = family.iter().map(|track| rank_of(side, track, config));
                share * ranks.fold(0.0, f32::max)
            })
            .sum();
        let own = family
            .iter()
            .map(|track| rank_of(&self.whole, track, config) - rank_of(book, track, config))
            .sum::<f32>()
            / family.len() as f32;
        let sound = mean(family.iter().map(|track| (&track.tags, 1.0)));
        let alike = others
            .iter()
            .map(|other| fit(&sound, other, &config.weights).score)
            .fold(0.0, f32::max);
        served + own - alike * config.theme_alike
    }
}

fn fits(scene: &Tags, track: &Track, config: &Config) -> bool {
    rank_of(scene, track, config) >= config.least_rank
}

fn rank_of(scene: &Tags, track: &Track, config: &Config) -> f32 {
    rank(&Moment::only(scene), &track.tags, config).0
}

/// The weighted mean of tags. A level that nobody knows does not count, and a tag that is not in a
/// list counts as zero.
fn mean<'t>(all: impl Iterator<Item = (&'t Tags, f32)> + Clone) -> Tags {
    let level = |read: fn(&Tags) -> Option<f32>| {
        let known = all
            .clone()
            .filter_map(|(tags, weight)| Some((read(tags)?, weight)));
        let (sum, weights) = known.fold((0.0, 0.0), |(sum, weights), (value, weight)| {
            (sum + value * weight, weights + weight)
        });
        (weights > 0.0).then(|| sum / weights)
    };
    let total: f32 = all.clone().map(|(_, weight)| weight).sum();
    Tags {
        mood: level(|tags| tags.mood.map(Mood::get)).map(Mood::clamped),
        energy: level(|tags| tags.energy.map(Amount::get)).map(Amount::clamped),
        tension: level(|tags| tags.tension.map(Amount::get)).map(Amount::clamped),
        functions: mean_list(
            all.clone().map(|(tags, weight)| (&tags.functions, weight)),
            total,
        ),
        settings: mean_list(
            all.clone().map(|(tags, weight)| (&tags.settings, weight)),
            total,
        ),
        colors: mean_list(all.map(|(tags, weight)| (&tags.colors, weight)), total),
    }
}

fn mean_list<'t, Tag: Copy + Ord + 't>(
    all: impl Iterator<Item = (&'t BTreeMap<Tag, Amount>, f32)>,
    total: f32,
) -> BTreeMap<Tag, Amount> {
    let mut sums = BTreeMap::<Tag, f32>::new();
    for (tags, weight) in all {
        for (tag, amount) in tags {
            *sums.entry(*tag).or_default() += amount.get() * weight;
        }
    }
    sums.into_iter()
        .map(|(tag, sum)| (tag, Amount::clamped(sum / total.max(f32::MIN_POSITIVE))))
        .collect()
}
