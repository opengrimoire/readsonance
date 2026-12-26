//! Chooses one track for a scene. The order is in [`choose`].

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use readsonance_music::catalog::{Name, TrackId};
use readsonance_music::vocabulary::{Tags, Vocals};
use serde::{Deserialize, Serialize};

use crate::themes::{Themes, Version};
use crate::track::{Choices, Source, SourceKind, Track};
use crate::{Aspect, Config, fit};

/// Why a track plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "why", content = "what")]
pub enum Reason {
    /// The person asked for it now.
    Listen,
    /// The person chose it for this scene.
    SceneLock,
    /// The person chose it for the book.
    BookLock,
    /// The person chose another track of its soundtrack for this place, but that one cannot play
    /// here.
    StandIn,
    /// It was made to repeat, and it still fits.
    Loop,
    /// It belongs to the theme of the character who leads the scene, and it is this side of it.
    Theme(Version),
    /// It shares this with the scene.
    Fits(Aspect),
    /// It is from the soundtrack that was playing.
    SameSoundtrack,
    /// Its peak arrives with the peak of the scene.
    PeakInTime,
    /// It does not fit this scene, but no other track fits it better.
    ToItsEnd,
    /// It was heard a short time ago, and no other track fits.
    OnlyThisFits,
}

/// What a track must fit.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Moment<'a> {
    /// The scene that the person reads.
    pub scene: &'a Tags,
    /// The next scene, when it starts before a track can change.
    pub next: Option<Next<'a>>,
    /// Time until the peak of the scene.
    pub peak: Option<Duration>,
    /// The character who leads the scene, if their theme can start now.
    pub theme: Option<usize>,
}

impl<'a> Moment<'a> {
    /// A scene without what comes next.
    pub fn only(scene: &'a Tags) -> Self {
        Self {
            scene,
            next: None,
            peak: None,
            theme: None,
        }
    }
}

impl Moment<'_> {
    /// The character whose theme can start: the one of the scene in which most of the track plays.
    fn theme_to_start(&self, config: &Config) -> Option<usize> {
        match self.next {
            Some(next) if next.left < config.least_play / 2 => next.theme,
            _ => self.theme,
        }
    }
}

/// A scene that starts soon.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Next<'a> {
    pub scene: &'a Tags,
    /// Time until it starts.
    pub left: Duration,
    /// The character who leads it, if their theme can start now.
    pub theme: Option<usize>,
}

impl<'a> Next<'a> {
    /// The scene as if it was here.
    fn alone(&self) -> Moment<'a> {
        Moment {
            theme: self.theme,
            ..Moment::only(self.scene)
        }
    }
}

/// The track that just ended.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Before<'a> {
    pub track: &'a TrackId,
    pub soundtrack: Option<&'a Name>,
    /// How long it has repeated itself.
    pub sounded: Duration,
    /// Whether the person asked for another one.
    pub skipped: bool,
}

/// Everything that a choice depends on.
pub(crate) struct Situation<'a> {
    pub now: Duration,
    pub config: &'a Config,
    pub tracks: &'a BTreeMap<TrackId, Track>,
    pub choices: &'a Choices,
    pub scene_lock: Option<&'a TrackId>,
    /// The players that are there.
    pub players: BTreeSet<SourceKind>,
    /// Sources that did not work.
    pub broken: &'a BTreeSet<Source>,
    /// When each track was last heard.
    pub heard: &'a BTreeMap<TrackId, Duration>,
    /// When the person skipped a track.
    pub skipped: &'a BTreeMap<TrackId, Duration>,
    pub themes: &'a Themes,
    /// The longest track of a theme that can start now. Themes are only a part of the music.
    pub theme_time: Duration,
    pub before: Option<Before<'a>>,
    /// Changes the order of tracks that are equally good.
    pub seed: u64,
}

/// A track, where to play it from, and why.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Choice {
    pub track: TrackId,
    pub source: Source,
    pub from: Duration,
    pub reasons: Vec<Reason>,
}

/// A track that fits, before one is chosen.
struct Candidate<'a> {
    track: &'a Track,
    source: &'a Source,
    rank: f32,
    from: Duration,
    reasons: Vec<Reason>,
}

impl Candidate<'_> {
    fn into_choice(self, first: Option<Reason>) -> Choice {
        Choice {
            track: self.track.id.clone(),
            source: self.source.clone(),
            from: self.from,
            reasons: first.into_iter().chain(self.reasons).collect(),
        }
    }
}

impl Situation<'_> {
    /// Where a track can play now. A file comes before a video.
    pub fn source<'t>(&self, track: &'t Track) -> Option<&'t Source> {
        track
            .sources
            .iter()
            .find(|source| self.players.contains(&source.kind()) && !self.broken.contains(source))
    }

    /// Whether the person and the kind of track allow it.
    pub fn is_allowed(&self, track: &Track) -> bool {
        // A voice that nobody checked can be a song, and words distract from reading.
        let voices = match track.vocals {
            Some(Vocals::Speech) => false,
            Some(Vocals::Lyrics) | None => self.choices.lyrics,
            Some(Vocals::None | Vocals::Wordless) => true,
        };
        let is_long = track.is_loop
            || track
                .length
                .is_none_or(|length| length >= self.config.least_length);
        let style = match (self.choices.style, track.style) {
            (Some(wanted), Some(style)) => wanted == style,
            (None, _) | (_, None) => true,
        };
        voices && is_long && style && !self.choices.blocked.contains(&track.id)
    }

    /// The track that the person locked here, if it can play.
    pub fn lock(&self) -> Option<(&Track, &Source, Reason)> {
        let locks = [
            (self.scene_lock, Reason::SceneLock),
            (self.choices.book_lock.as_ref(), Reason::BookLock),
        ];
        locks.into_iter().find_map(|(lock, reason)| {
            let track = self.tracks.get(lock?)?;
            let blocked = self.choices.blocked.contains(&track.id);
            Some((track, self.source(track).filter(|_| !blocked)?, reason))
        })
    }

    /// The soundtrack of the track that the person locked here, when that one cannot play.
    pub fn missing(&self) -> Option<&Name> {
        if self.lock().is_some() {
            return None;
        }
        let locks = self.scene_lock.into_iter().chain(&self.choices.book_lock);
        locks
            .filter(|lock| !self.choices.blocked.contains(lock))
            .find_map(|lock| self.tracks.get(lock)?.soundtrack.as_ref())
    }

    /// Whether a track plays for the one that the person locked here.
    pub fn is_stand_in(&self, track: &Track) -> bool {
        let missing = self.missing();
        missing.is_some() && missing == track.soundtrack.as_ref()
    }

    /// The choice that the person already made for this place.
    pub fn locked(&self) -> Option<Choice> {
        let (track, source, reason) = self.lock()?;
        Some(Choice {
            track: track.id.clone(),
            source: source.clone(),
            from: Duration::ZERO,
            reasons: vec![reason],
        })
    }

    fn is_within_rest(&self, times: &BTreeMap<TrackId, Duration>, track: &TrackId) -> bool {
        times
            .get(track)
            .is_some_and(|time| self.now.saturating_sub(*time) < self.config.rest)
    }

    /// Every track that fits and can play.
    fn candidates(&self, moment: &Moment<'_>) -> Vec<Candidate<'_>> {
        self.tracks
            .values()
            .filter(|track| self.is_allowed(track) && !self.is_within_rest(self.skipped, &track.id))
            .filter_map(|track| {
                let source = self.source(track)?;
                let (rank, aspects) = rank(moment, &track.tags, self.config);
                (rank >= self.config.least_rank).then(|| Candidate {
                    track,
                    source,
                    rank,
                    from: Duration::ZERO,
                    reasons: aspects.into_iter().map(Reason::Fits).collect(),
                })
            })
            .collect()
    }

    /// Whether a track can start only when nothing else fits, because it was heard or because it
    /// belongs to a theme that does not start now. A theme has its own time to rest.
    fn is_tired(&self, track: &Track, theme: Option<usize>) -> bool {
        match self.themes.owner(&track.id) {
            Some(owner) => theme != Some(owner) || track.expected(self.config) > self.theme_time,
            None => self.is_within_rest(self.heard, &track.id),
        }
    }

    /// Adds what makes a good track better: its soundtrack, its source and its peak.
    fn improve(&self, candidate: &mut Candidate<'_>, moment: &Moment<'_>) {
        let soundtrack = self.before.and_then(|before| before.soundtrack);
        if soundtrack.is_some() && soundtrack == candidate.track.soundtrack.as_ref() {
            candidate.rank += self.config.same_soundtrack;
            candidate.reasons.push(Reason::SameSoundtrack);
        }
        if self.themes.owner(&candidate.track.id).is_some() {
            candidate.rank += self.config.theme;
            let version = Version::of(&candidate.track.tags);
            candidate.reasons.insert(0, Reason::Theme(version));
        }
        if candidate.source.kind() == SourceKind::Files {
            candidate.rank += self.config.local_file;
        }
        if let Some(from) = self.start_for_peak(candidate.track, moment.peak) {
            candidate.rank += self.config.peak_in_time;
            candidate.from = from;
            candidate.reasons.push(Reason::PeakInTime);
        }
    }

    /// Where a track starts so that its peak arrives in time, if that is possible.
    fn start_for_peak(&self, track: &Track, scene_peak: Option<Duration>) -> Option<Duration> {
        let (scene_peak, peak, length) = (scene_peak?, track.peak?, track.length?);
        if scene_peak.abs_diff(peak) <= self.config.peak_distance {
            return Some(Duration::ZERO);
        }
        let from = peak.checked_sub(scene_peak)?;
        let skips_much = from > length.mul_f32(self.config.most_skipped);
        let is_long_enough = length.saturating_sub(from) >= self.config.least_play;
        (!skips_much && is_long_enough).then_some(from)
    }

    /// Mixes the ID with the seed, so that two sessions do not start with the same track.
    fn shuffle(&self, track: &TrackId) -> u64 {
        let start = 0xCBF2_9CE4_8422_2325 ^ self.seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        track.as_str().bytes().fold(start, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01B3)
        })
    }
}

/// How well a track fits a moment, from -1 to 1, and what agrees. A track with few tags gets a
/// weaker rank, because the parts that nobody described can be wrong.
pub(crate) fn rank(moment: &Moment<'_>, track: &Tags, config: &Config) -> (f32, Vec<Aspect>) {
    let against = |scene: &Tags| {
        let fit = fit(scene, track, &config.weights);
        let trust = fit.compared / (fit.compared + config.doubt).max(f32::MIN_POSITIVE);
        (fit.score * trust, fit.reasons)
    };
    let (rank, reasons) = against(moment.scene);
    let Some(next) = moment.next else {
        return (rank, reasons);
    };
    let share = 1.0 - next.left.as_secs_f32() / config.least_play.as_secs_f32();
    let (after, after_reasons) = against(next.scene);
    if rank.min(after) < config.clash_rank {
        return (rank.min(after), reasons);
    }
    let reasons = if share > 0.5 && !after_reasons.is_empty() {
        after_reasons
    } else {
        reasons
    };
    (rank * (1.0 - share) + after * share, reasons)
}

/// Chooses a track, also when the next scene is near and no track fits both. Then the longer part
/// decides: the current scene, a short silence, or the next scene when it is almost there.
pub(crate) fn choose_near_border(situation: &Situation<'_>, moment: &Moment<'_>) -> Option<Choice> {
    choose(situation, moment).or_else(|| match moment.next? {
        next if next.left <= situation.config.early => choose(situation, &next.alone()),
        next if next.left >= situation.config.least_play / 2 => choose(
            situation,
            &Moment {
                next: None,
                peak: None,
                ..*moment
            },
        ),
        _ => None,
    })
}

/// Chooses a track in this order:
///
/// 1. The track that the person locked for the scene, or for the book.
///    When that one cannot play here, only its soundtrack counts from here on, if any of it fits.
/// 2. The same track, when it was made to repeat, still fits and has not repeated for too long.
/// 3. A track that fits and has rested. The best ones are equal, and the one heard longest ago wins.
///    A track of a theme counts only when that theme can start now, and then it ranks higher.
/// 4. Another track that fits, but not one of a theme or the one that just ended if there is
///    another one.
/// 5. Nothing.
///
/// The time to rest can give way. The least rank, a skip and a block never do.
pub(crate) fn choose(situation: &Situation<'_>, moment: &Moment<'_>) -> Option<Choice> {
    if let Some(choice) = situation.locked() {
        return Some(choice);
    }
    let candidates = situation.candidates(moment);
    let (near, others): (Vec<_>, Vec<_>) = candidates
        .into_iter()
        .partition(|candidate| situation.is_stand_in(candidate.track));
    if near.is_empty() {
        return choose_from(situation, moment, others);
    }
    let mut choice = choose_from(situation, moment, near)?;
    choice.reasons.insert(0, Reason::StandIn);
    Some(choice)
}

/// The rules of [`choose`] after the locked track.
fn choose_from(
    situation: &Situation<'_>,
    moment: &Moment<'_>,
    mut candidates: Vec<Candidate<'_>>,
) -> Option<Choice> {
    let last_heard = |candidate: &Candidate<'_>| situation.heard.get(&candidate.track.id).copied();
    if let Some(before) = situation.before
        && !before.skipped
        && before.sounded < situation.config.longest_loop
        && let Some(index) = candidates.iter().position(|candidate| {
            let track = candidate.track;
            let is_theme = situation.themes.owner(&track.id).is_some();
            track.is_loop
                && track.id == *before.track
                && (!is_theme || track.expected(situation.config) <= situation.theme_time)
        })
    {
        return Some(
            candidates
                .swap_remove(index)
                .into_choice(Some(Reason::Loop)),
        );
    }
    let theme = moment.theme_to_start(situation.config);
    let (rested, tired): (Vec<_>, Vec<_>) = candidates
        .into_iter()
        .partition(|candidate| !situation.is_tired(candidate.track, theme));
    if rested.is_empty() {
        let ended = situation.before.map(|before| before.track);
        return tired
            .into_iter()
            .min_by_key(|candidate| {
                let track = &candidate.track.id;
                let is_theme = situation.themes.owner(track).is_some();
                (Some(track) == ended, is_theme, last_heard(candidate))
            })
            .map(|candidate| candidate.into_choice(Some(Reason::OnlyThisFits)));
    }
    let mut rested = rested;
    for candidate in &mut rested {
        situation.improve(candidate, moment);
    }
    let best = rested
        .iter()
        .map(|candidate| candidate.rank)
        .fold(f32::MIN, f32::max);
    rested
        .into_iter()
        .filter(|candidate| candidate.rank >= best - situation.config.near_best)
        .min_by_key(|candidate| {
            (
                last_heard(candidate),
                Reverse(situation.shuffle(&candidate.track.id)),
            )
        })
        .map(|candidate| candidate.into_choice(None))
}
