//! The states of the music and everything that changes them.
//!
//! Only this file changes the state. The caller passes the time and what happened, and does what
//! the commands say.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use readsonance_book::Locator;
use readsonance_music::TagCorrection;
use readsonance_music::catalog::{Name, TrackId};
use readsonance_scenes::{Character, CueSheet, Scene};
use serde::{Deserialize, Serialize};

mod cast;
mod met;
mod plan;

use cast::Cast;
pub use met::{Met, ThemeTrack};
pub use plan::{BookPlan, Plan, PlannedScene, PlannedTrack, ScenePlan};

use crate::choice::{Before, Choice, Moment, Next, Reason, Situation, choose_near_border, rank};
use crate::cues::Cues;
use crate::reading::{Extent, Reading, Screen};
use crate::track::{Choices, Source, SourceKind, Track};
use crate::{Aspect, Config};

/// The number of one play of a track. A message about another play is late, so it is ignored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PlayId(pub u64);

/// Something that happened.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The person turned the music on or off.
    Music(bool),
    /// A book opened. The numbers are the lengths of its sections, in counted characters.
    Opened(Vec<u32>),
    /// The book closed.
    Closed,
    /// The scenes that are known now. `complete` says that the whole book is analyzed.
    Cues {
        /// The scenes.
        sheet: CueSheet,
        /// Whether the whole book is analyzed.
        complete: bool,
    },
    /// The characters of the book, the most important first.
    Characters(Vec<Character>),
    /// The part of the book on the screen.
    Shown {
        /// The first character.
        start: Locator,
        /// The place after the last character.
        end: Locator,
    },
    /// Nobody knows whether the person still reads, because their device does not answer. The track
    /// goes on to its end, and nothing follows it until the next [`Event::Shown`] or a button.
    Gone,
    /// Every track that the person has.
    Tracks(Vec<Track>),
    /// The players that are there now.
    Players(BTreeSet<SourceKind>),
    /// What the person chose for the book.
    Choices(Choices),
    /// The person pressed pause in the app.
    Pause,
    /// The person pressed play in the app.
    Resume,
    /// The person asked for another track.
    Skip,
    /// The person wants to hear this track now, whatever the scene is.
    Listen(TrackId),
    /// A player says something about a play.
    Player(PlayId, Signal),
}

/// What a player says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    /// The track sounds.
    Sounding,
    /// The track waits for something, such as an ad or the network.
    Holding,
    /// The browser needs a click of the person before it plays sound.
    Blocked,
    /// The track ends, or it is time to start the next one over its end.
    Ended,
    /// The source does not work.
    Failed,
    /// The person paused in the player.
    Paused,
    /// The person continued in the player.
    Resumed,
    /// The person uses the player for something else, or closed it.
    Taken,
}

/// How one track follows another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Change {
    /// The track before ended, or there was none.
    Continuation,
    /// The scene changed, so the track before leaves slowly. A player that can, starts the new one
    /// over its end.
    Scene,
    /// The person asked for it, so it happens at once.
    Person,
}

/// Something that a player must do.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Play a track and stop the one before it.
    Play {
        /// The number of this play.
        play: PlayId,
        /// The track.
        track: TrackId,
        /// Where to play it from.
        source: Source,
        /// Where it starts.
        from: Duration,
        /// How it follows the track before it.
        change: Change,
    },
    /// Pause the track.
    Pause(PlayId),
    /// Continue the track.
    Resume(PlayId),
    /// Fade out and stop.
    Stop(PlayId),
}

/// Why there is no music, when it can start by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Silence {
    /// No book is open, or no page counts yet.
    Reading,
    /// This part of the book is not analyzed yet.
    Analysis,
    /// No track fits the scene.
    NoFit,
    /// The person has no track that can play.
    NoTracks,
    /// Nobody has moved the book for a long time.
    Idle,
}

/// Why there is no music until the person does something.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Trouble {
    /// The person closed the player, or uses it for something else.
    Taken,
    /// The player went away.
    Lost,
    /// Several sources in a row did not work.
    Failing,
}

/// What a player does with the track.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Sound {
    /// The player has not answered yet.
    Starting,
    /// The track sounds.
    Sounding,
    /// An ad plays, or the network is slow.
    Holding,
    /// The browser needs a click of the person.
    Blocked,
}

/// One play of a track.
#[derive(Clone, Debug, PartialEq)]
struct Play {
    id: PlayId,
    track: TrackId,
    soundtrack: Option<Name>,
    source: Source,
    reasons: Vec<Reason>,
    sound: Sound,
    /// When the sound state started.
    since: Duration,
    /// How long it sounded before that.
    sounded: Duration,
    /// How long the same track repeated itself before this play.
    repeated: Duration,
    /// The start of the scene that it was compared with.
    scene: Option<u64>,
    /// It ended or failed while it was paused, so there is nothing to continue.
    is_over: bool,
}

impl Play {
    /// How long it has sounded, without pauses and ads.
    fn sounded(&self, now: Duration) -> Duration {
        match self.sound {
            Sound::Sounding => self.sounded + now.saturating_sub(self.since),
            Sound::Starting | Sound::Holding | Sound::Blocked => self.sounded,
        }
    }

    /// The choice of the person that it follows.
    fn lock(&self) -> Option<Reason> {
        let first = self.reasons.first().copied();
        first.filter(|reason| matches!(reason, Reason::SceneLock | Reason::BookLock))
    }

    fn set(&mut self, sound: Sound, now: Duration) {
        self.sounded = self.sounded(now);
        self.sound = sound;
        self.since = now;
    }
}

/// The states. Each one has the data that only it needs.
#[derive(Clone, Debug, PartialEq)]
enum State {
    Off,
    Waiting(Silence),
    Playing(Play),
    /// The track does not fit the scene, but it has not sounded for long enough.
    Planned(Play),
    Paused(Play),
    Unavailable(Trouble),
}

/// What the interface shows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "state")]
pub enum Status {
    /// The person turned the music off.
    Off,
    /// No music now. It starts by itself.
    Waiting {
        /// Why.
        silence: Silence,
    },
    /// A track plays.
    Playing(NowPlaying),
    /// A track plays, and another one follows soon because the scene changed.
    Planned(NowPlaying),
    /// The person paused the track.
    Paused(NowPlaying),
    /// No music until the person does something.
    Unavailable {
        /// Why.
        trouble: Trouble,
    },
}

/// The track of the moment.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NowPlaying {
    /// The number of the play.
    pub play: PlayId,
    /// The track.
    pub track: TrackId,
    /// Where it plays from.
    pub source: Source,
    /// Why it plays, the most important reason first.
    pub reasons: Vec<Reason>,
    /// What the player does.
    pub sound: Sound,
}

impl From<&Play> for NowPlaying {
    fn from(play: &Play) -> Self {
        Self {
            play: play.id,
            track: play.track.clone(),
            source: play.source.clone(),
            reasons: play.reasons.clone(),
            sound: play.sound,
        }
    }
}

/// Decides what plays. It has no clock: every call says the time, which only grows. The caller
/// starts it with a time since any fixed moment, and uses the same one for the tracks heard before.
#[derive(Clone, Debug)]
pub struct Director {
    config: Config,
    seed: u64,
    state: State,
    reading: Reading,
    cues: Arc<Cues>,
    cast: Cast,
    tracks: Arc<BTreeMap<TrackId, Track>>,
    players: BTreeSet<SourceKind>,
    choices: Choices,
    heard: BTreeMap<TrackId, Duration>,
    skipped: BTreeMap<TrackId, Duration>,
    broken: BTreeSet<Source>,
    failures: BTreeMap<SourceKind, u32>,
    plays: u64,
    commands: Vec<Command>,
    /// The last time that the director looked at everything.
    reviewed: Duration,
}

impl Director {
    /// Starts with the music off. `heard` says when each track was last heard, also in earlier
    /// sessions. The seed changes the order of tracks that are equally good.
    pub fn new(config: Config, seed: u64, heard: BTreeMap<TrackId, Duration>) -> Self {
        Self {
            reading: Reading::new(&config),
            config,
            seed,
            state: State::Off,
            cues: Arc::default(),
            cast: Cast::default(),
            tracks: Arc::default(),
            players: BTreeSet::new(),
            choices: Choices::default(),
            heard,
            skipped: BTreeMap::new(),
            broken: BTreeSet::new(),
            failures: BTreeMap::new(),
            plays: 0,
            commands: Vec::new(),
            reviewed: Duration::ZERO,
        }
    }

    /// When each track was last heard, to store it for the next session.
    pub fn heard(&self) -> &BTreeMap<TrackId, Duration> {
        &self.heard
    }

    /// What the interface shows.
    pub fn status(&self) -> Status {
        match &self.state {
            State::Off => Status::Off,
            State::Waiting(silence) => Status::Waiting { silence: *silence },
            State::Playing(play) => Status::Playing(play.into()),
            State::Planned(play) => Status::Planned(play.into()),
            State::Paused(play) => Status::Paused(play.into()),
            State::Unavailable(trouble) => Status::Unavailable { trouble: *trouble },
        }
    }

    /// What the person chose for the book.
    pub fn choices(&self) -> &Choices {
        &self.choices
    }

    /// The scene that the person reads, and the track that they chose for it, also when it cannot
    /// play now.
    pub fn scene_here(&self, now: Duration) -> Option<(&Scene, Option<&TrackId>)> {
        let cue = &self.cues.list[self.scene(now)?];
        Some((&cue.scene, cue.lock.as_ref()))
    }

    /// What plays in each scene, as far as it can be said now. It is a copy, so it can be made
    /// where the player is and used elsewhere.
    pub fn plan(&self, now: Duration) -> Plan {
        Plan::new(self.clone(), now)
    }

    /// Takes something that happened and says what the players must do.
    pub fn handle(&mut self, now: Duration, event: Event) -> Vec<Command> {
        self.reading.advance(now, &self.config);
        if matches!(
            event,
            Event::Music(true) | Event::Resume | Event::Skip | Event::Listen(_)
        ) {
            self.reading.touch(now);
        }
        match event {
            Event::Music(on) => self.turn(on, now),
            Event::Opened(sections) => {
                self.cues = Arc::new(Cues::new(Extent::new(&sections)));
                self.forget_cast();
                self.reading.restart();
                self.forget_scene();
            }
            Event::Closed => {
                self.cues = Arc::default();
                self.reading.restart();
                self.close(now);
                self.forget_cast();
            }
            Event::Cues { sheet, complete } => self.learn(sheet, complete, now),
            Event::Characters(characters) => self.meet_characters(characters, now),
            Event::Shown { start, end } => {
                let start = self.cues.extent.at(start);
                let end = self.cues.extent.at(end).max(start + 1);
                self.reading.show(Screen { start, end }, now, &self.config);
            }
            Event::Gone => self.reading.leave(),
            Event::Tracks(tracks) => {
                let owner = self.owner_now();
                let tracks = tracks.into_iter().map(|track| (track.id.clone(), track));
                self.tracks = Arc::new(tracks.collect());
                self.recognize();
                self.find_themes(owner, now);
                self.obey(now);
            }
            Event::Players(players) => self.meet(players, now),
            Event::Choices(choices) => self.choose(choices, now),
            Event::Pause => self.pause(now, true),
            Event::Resume => self.resume(now, true),
            Event::Skip => self.skip(now),
            Event::Listen(track) => self.listen(&track, now),
            Event::Player(play, signal) => self.hear(play, signal, now),
        }
        self.review(now);
        std::mem::take(&mut self.commands)
    }

    /// Does what the time asks for. Call it at [`Director::wake`].
    pub fn tick(&mut self, now: Duration) -> Vec<Command> {
        self.reading.advance(now, &self.config);
        self.review(now);
        std::mem::take(&mut self.commands)
    }

    /// The next time that something can change without an event. It can be in the past, when the
    /// caller comes late: then it calls [`Director::tick`] at once.
    pub fn wake(&self) -> Option<Duration> {
        // The present would hide a moment that passed after the last review.
        let now = self.reviewed;
        let settles = self.reading.settles();
        let next_scene = self
            .reading
            .point(now)
            .and_then(|point| self.cues.list.get(self.cues.after(point)))
            .and_then(|cue| self.reading.arrival(cue.start));
        // The music of the next scene can come a moment before it.
        let early = next_scene.and_then(|time| time.checked_sub(self.config.early));
        let own = match &self.state {
            State::Off | State::Paused(_) | State::Unavailable(_) | State::Waiting(_) => None,
            State::Playing(play) | State::Planned(play) if play.sound == Sound::Starting => {
                Some(play.since + self.config.start_limit)
            }
            State::Planned(play) if play.sound == Sound::Sounding => {
                Some(now + self.config.least_play.saturating_sub(play.sounded(now)))
            }
            State::Playing(_) | State::Planned(_) => None,
        };
        [settles, early, next_scene, own]
            .into_iter()
            .flatten()
            .filter(|time| *time > now)
            .min()
    }

    fn turn(&mut self, on: bool, now: Duration) {
        match (&self.state, on) {
            (State::Off, true) => self.try_again(),
            (State::Off, false) => {}
            (_, true) => self.resume(now, true),
            (_, false) => {
                self.leave(now, true);
                self.state = State::Off;
            }
        }
    }

    /// The corrections of the tags of this scene.
    fn said_here(&self, now: Duration) -> Vec<TagCorrection> {
        self.scene(now)
            .map(|index| self.cues.list[index].said.clone())
            .unwrap_or_default()
    }

    fn learn(&mut self, sheet: CueSheet, complete: bool, now: Duration) {
        let lock = self.lock_here(now);
        let said = self.said_here(now);
        let before = self.scene_start(now);
        Arc::make_mut(&mut self.cues).learn(sheet, complete, &self.choices);
        self.suggest(now);
        // The borders and the tags move while the book is analyzed. That alone is not a new scene.
        let after = self.scene_start(now);
        if let State::Playing(play) | State::Paused(play) = &mut self.state
            && before.is_some()
            && play.scene == before
        {
            play.scene = after;
        }
        // The person said something about a place that is in this scene since now.
        if self.said_here(now) != said {
            self.forget_scene();
        }
        if self.lock_here(now).is_some_and(|new| Some(new) != lock) {
            self.obey(now);
        }
    }

    /// Takes what the person chose. Only new tags for this scene make it a new one.
    fn choose(&mut self, choices: Choices, now: Duration) {
        let said = self.said_here(now);
        let lock = self.lock_here(now);
        self.choices = choices;
        Arc::make_mut(&mut self.cues).follow(&self.choices);
        self.suggest(now);
        if self.said_here(now) != said {
            self.forget_scene();
        }
        let new = self.lock_here(now);
        if new.is_some() && new != lock {
            self.stop_listening(now);
        }
        self.obey(now);
    }

    /// The track must be compared again, because another book opened or the scene is another one.
    fn forget_scene(&mut self) {
        if let State::Playing(play) | State::Planned(play) | State::Paused(play) = &mut self.state {
            play.scene = None;
        }
    }

    /// Players came or went. A player that comes back is a new chance, because the person did it.
    fn meet(&mut self, players: BTreeSet<SourceKind>, now: Duration) {
        let is_new = players.difference(&self.players).next().is_some();
        for kind in players.difference(&self.players) {
            self.failures.remove(kind);
            self.broken.retain(|source| source.kind() != *kind);
        }
        self.players = players;
        self.suggest(now);
        match &self.state {
            State::Playing(play) | State::Planned(play) | State::Paused(play)
                if !self.players.contains(&play.source.kind()) =>
            {
                self.leave(now, false);
                self.state = State::Unavailable(Trouble::Lost);
            }
            State::Unavailable(_) if is_new => self.state = State::Waiting(Silence::Reading),
            _ => {}
        }
    }

    /// The track that plays can have another ID now, because the person joined it with another one.
    fn recognize(&mut self) {
        if let State::Playing(play) | State::Planned(play) | State::Paused(play) = &mut self.state
            && !self
                .tracks
                .get(&play.track)
                .is_some_and(|track| track.sources.contains(&play.source))
            && let Some(track) = self
                .tracks
                .values()
                .find(|track| track.sources.contains(&play.source))
        {
            play.track = track.id.clone();
        }
    }

    /// Follows a new choice of the person at once, without the least time of a track.
    fn obey(&mut self, now: Duration) {
        if let State::Playing(play) | State::Planned(play) = &self.state
            && self.is_refused(play, now)
        {
            self.follow(now, Change::Person, false);
        }
    }

    /// A choice for this place is newer than the wish to hear another track.
    fn stop_listening(&mut self, now: Duration) {
        if let State::Playing(play) | State::Planned(play) | State::Paused(play) = &self.state
            && play.reasons.first() == Some(&Reason::Listen)
        {
            let reasons = self.reasons_here(&play.track, now);
            if let State::Playing(play) | State::Planned(play) | State::Paused(play) =
                &mut self.state
            {
                play.reasons = reasons;
            }
        }
    }

    /// Keeps the reason true when a choice of the person starts or stops to count for this track.
    fn explain(&mut self, now: Duration) {
        let (State::Playing(play) | State::Planned(play) | State::Paused(play)) = &self.state
        else {
            return;
        };
        let lock = self.lock_on(&play.track, now);
        let is_same = match play.reasons.first() {
            // The wish to hear a track is newer than the choice for the place.
            Some(Reason::Listen) => lock.is_none(),
            first => {
                let stands_in = first == Some(&Reason::StandIn);
                play.lock() == lock && stands_in == self.stands_in(&play.track, now)
            }
        };
        if is_same {
            return;
        }
        let reasons = self.reasons_here(&play.track, now);
        if let State::Playing(play) | State::Planned(play) | State::Paused(play) = &mut self.state {
            play.reasons = reasons;
            // Without the choice, the track must be compared with the scene again.
            if lock.is_none() {
                play.scene = None;
            }
        }
    }

    /// The track that the person chose for this place, if it can play.
    fn lock_here(&self, now: Duration) -> Option<(TrackId, Reason)> {
        let situation = self.situation(now, self.scene(now), None);
        let (track, _, reason) = situation.lock()?;
        Some((track.id.clone(), reason))
    }

    /// The choice of the person that keeps this track here, if there is one.
    fn lock_on(&self, track: &TrackId, now: Duration) -> Option<Reason> {
        let (locked, reason) = self.lock_here(now)?;
        (locked == *track).then_some(reason)
    }

    /// Whether a track plays for one that the person chose for this place and that cannot play.
    fn stands_in(&self, track: &TrackId, now: Duration) -> bool {
        let situation = self.situation(now, self.scene(now), None);
        let track = self.tracks.get(track);
        track.is_some_and(|track| situation.is_stand_in(track))
    }

    /// Whether the person chose a track for this place that cannot play, and another one than this
    /// is the nearest to it.
    fn waits_for_stand_in(&self, track: &TrackId, now: Duration) -> bool {
        let situation = self.situation(now, self.scene(now), None);
        situation.missing().is_some()
            && !self.stands_in(track, now)
            && self
                .decide(now, None)
                .is_ok_and(|choice| choice.reasons.first() == Some(&Reason::StandIn))
    }

    /// How well a track fits the scene that the person reads, and what they share.
    fn fit_here(&self, track: &TrackId, now: Duration) -> Option<(f32, Vec<Aspect>)> {
        let cue = &self.cues.list[self.scene(now)?];
        let track = self.tracks.get(track)?;
        Some(rank(
            &Moment::only(&cue.scene.tags),
            &track.tags,
            &self.config,
        ))
    }

    /// Why a track that already plays goes on in the scene of this moment.
    pub(super) fn reasons_here(&self, track: &TrackId, now: Duration) -> Vec<Reason> {
        if let Some(lock) = self.lock_on(track, now) {
            return vec![lock];
        }
        let stand_in = self.stands_in(track, now).then_some(Reason::StandIn);
        let theme = self.theme_here(track, now).map(Reason::Theme);
        let fit: Vec<Reason> = match self.fit_here(track, now) {
            Some((rank, aspects)) if rank >= self.config.least_rank => {
                let aspects = aspects.into_iter().map(Reason::Fits);
                theme.into_iter().chain(aspects).collect()
            }
            _ => vec![Reason::ToItsEnd],
        };
        stand_in.into_iter().chain(fit).collect()
    }

    /// Whether the person chose another track, does not want this one, or does not have it any more.
    fn is_refused(&self, play: &Play, now: Duration) -> bool {
        if play.reasons.first() == Some(&Reason::Listen) {
            let has_source = |track: &Track| track.sources.contains(&play.source);
            return self.choices.blocked.contains(&play.track)
                || !self.tracks.get(&play.track).is_some_and(has_source);
        }
        let situation = self.situation(now, self.scene(now), None);
        match situation.lock() {
            Some((track, ..)) => track.id != play.track,
            None => self.tracks.get(&play.track).is_none_or(|track| {
                !track.sources.contains(&play.source) || !situation.is_allowed(track)
            }),
        }
    }

    fn pause(&mut self, now: Duration, tell: bool) {
        match std::mem::replace(&mut self.state, State::Off) {
            State::Playing(mut play) | State::Planned(mut play) => {
                play.sounded = play.sounded(now);
                play.since = now;
                if tell {
                    self.commands.push(Command::Pause(play.id));
                }
                self.state = State::Paused(play);
            }
            other => self.state = other,
        }
    }

    fn resume(&mut self, now: Duration, tell: bool) {
        match std::mem::replace(&mut self.state, State::Off) {
            State::Paused(play) if play.is_over => {
                self.state = State::Paused(play);
                self.follow(now, Change::Continuation, false);
            }
            State::Paused(play) if self.is_refused(&play, now) => {
                self.state = State::Paused(play);
                self.follow(now, Change::Person, false);
            }
            State::Paused(mut play) => {
                play.since = now;
                if tell {
                    self.commands.push(Command::Resume(play.id));
                }
                self.state = State::Playing(play);
            }
            State::Unavailable(_) => self.try_again(),
            other => self.state = other,
        }
    }

    /// Starts again because the person asked for it, also with the sources that did not work.
    fn try_again(&mut self) {
        self.failures.clear();
        self.broken.clear();
        self.state = State::Waiting(Silence::Reading);
    }

    fn skip(&mut self, now: Duration) {
        if let State::Playing(play) | State::Planned(play) | State::Paused(play) = &self.state {
            // The track that the person chose for this place would only start again.
            if self.lock_on(&play.track, now).is_some() {
                return;
            }
            self.skipped.insert(play.track.clone(), now);
            self.follow(now, Change::Person, true);
        }
    }

    /// Plays a track because the person asked for it. It stays until the scene changes. Then it must
    /// fit, as any other track. Nothing changes when it cannot play.
    fn listen(&mut self, id: &TrackId, now: Duration) {
        if let State::Playing(play) | State::Planned(play) = &self.state
            && play.track == *id
        {
            let mut play = play.clone();
            if matches!(self.state, State::Planned(_)) {
                play.scene = self.scene_start(now);
                play.reasons = vec![Reason::Listen];
                self.state = State::Playing(play);
            }
            return;
        }
        if matches!(self.state, State::Off | State::Unavailable(_)) {
            self.failures.clear();
            self.broken.clear();
        }
        let source = self.tracks.get(id).and_then(|track| {
            let source = self.situation(now, None, None).source(track)?;
            (!self.choices.blocked.contains(id)).then(|| source.clone())
        });
        let Some(source) = source else {
            return;
        };
        self.leave(now, false);
        let choice = Choice {
            track: id.clone(),
            source,
            from: Duration::ZERO,
            reasons: vec![Reason::Listen],
        };
        self.start(now, choice, Change::Person, Duration::ZERO);
    }

    fn hear(&mut self, id: PlayId, signal: Signal, now: Duration) {
        let is_paused = matches!(self.state, State::Paused(_));
        let (State::Playing(play) | State::Planned(play) | State::Paused(play)) = &mut self.state
        else {
            return;
        };
        if play.id != id {
            return;
        }
        match signal {
            Signal::Sounding | Signal::Holding | Signal::Blocked => {
                let sound = match signal {
                    Signal::Holding => Sound::Holding,
                    Signal::Blocked => Sound::Blocked,
                    _ => Sound::Sounding,
                };
                if is_paused {
                    // The answer to a command that the pause overtook. The time does not count.
                    play.sound = sound;
                    return;
                }
                if play.sound != sound {
                    play.set(sound, now);
                }
                if sound == Sound::Sounding {
                    self.cast.keep(play, &self.cues.characters);
                    self.heard.insert(play.track.clone(), now);
                    self.failures.remove(&play.source.kind());
                }
            }
            Signal::Ended if is_paused => play.is_over = true,
            Signal::Ended => self.follow(now, Change::Continuation, false),
            Signal::Failed => self.fail(now),
            Signal::Paused => self.pause(now, false),
            Signal::Resumed => self.resume(now, false),
            Signal::Taken => {
                self.leave(now, false);
                self.state = State::Unavailable(Trouble::Taken);
            }
        }
    }

    /// Tries another source, but not without an end.
    fn fail(&mut self, now: Duration) {
        let is_paused = matches!(self.state, State::Paused(_));
        let (State::Playing(play) | State::Planned(play) | State::Paused(play)) = &mut self.state
        else {
            return;
        };
        let kind = play.source.kind();
        self.broken.insert(play.source.clone());
        let failures = self.failures.entry(kind).or_default();
        *failures += 1;
        if is_paused {
            play.is_over = true;
            return;
        }
        self.leave(now, false);
        self.state = if self.working_players().is_empty() {
            State::Unavailable(Trouble::Failing)
        } else {
            State::Waiting(Silence::NoFit)
        };
    }

    /// The players that are there and did not fail several times in a row.
    fn working_players(&self) -> BTreeSet<SourceKind> {
        let failures = |kind| self.failures.get(kind).copied().unwrap_or(0);
        self.players
            .iter()
            .filter(|kind| failures(kind) < self.config.most_failures)
            .copied()
            .collect()
    }

    /// Ends the current play. `tell` is false when the player already knows.
    fn leave(&mut self, now: Duration, tell: bool) {
        if let State::Playing(play) | State::Planned(play) | State::Paused(play) = &mut self.state {
            let time = play.sounded(now);
            if !time.is_zero() {
                self.heard.insert(play.track.clone(), now);
                self.cast.count(&play.track, time);
                // Its time is counted now. It must not count again until another play replaces it.
                play.sounded = Duration::ZERO;
                play.since = now;
            }
            if tell {
                self.commands.push(Command::Stop(play.id));
            }
        }
    }

    /// The music ends with the book. After a pause, it does not start alone in the next book.
    fn close(&mut self, now: Duration) {
        self.leave(now, true);
        self.state = match self.state {
            State::Playing(_) | State::Planned(_) | State::Waiting(_) => {
                State::Waiting(Silence::Reading)
            }
            State::Paused(_) | State::Off => State::Off,
            State::Unavailable(trouble) => State::Unavailable(trouble),
        };
    }

    /// The scene that the person reads now.
    fn scene(&self, now: Duration) -> Option<usize> {
        self.cues.at(self.reading.point(now)?)
    }

    fn scene_start(&self, now: Duration) -> Option<u64> {
        self.scene(now).map(|index| self.cues.list[index].start)
    }

    fn situation<'a>(
        &'a self,
        now: Duration,
        scene: Option<usize>,
        before: Option<Before<'a>>,
    ) -> Situation<'a> {
        let scene_lock = scene.and_then(|scene| self.cues.list[scene].lock.as_ref());
        Situation {
            now,
            config: &self.config,
            tracks: &self.tracks,
            choices: &self.choices,
            scene_lock,
            players: self.working_players(),
            broken: &self.broken,
            heard: &self.heard,
            skipped: &self.skipped,
            themes: &self.cast.themes,
            theme_time: self.theme_time(now),
            before,
            seed: self.seed,
        }
    }

    /// The scene, the time to its peak, and the next scene when it starts before the track that is
    /// chosen now can change.
    fn moment(&self, now: Duration, index: usize) -> Option<Moment<'_>> {
        let point = self.reading.point(now)?;
        let cue = self.cues.list.get(index)?;
        let left = self.reading.time_for(cue.end.saturating_sub(point));
        let next = self
            .cues
            .list
            .get(index + 1)
            .filter(|next| self.cues.complete || next.start == cue.end)
            .filter(|_| left < self.config.least_play)
            .map(|next| Next {
                scene: &next.scene.tags,
                left,
                theme: self.theme_to_start(next.leader, now),
            });
        let peak = cue
            .scene
            .peak
            .and_then(|peak| self.cues.extent.at(peak.at).checked_sub(point))
            .map(|distance| self.reading.time_for(distance));
        Some(Moment {
            scene: &cue.scene.tags,
            next,
            peak,
            theme: self.theme_to_start(cue.leader, now),
        })
    }

    /// Chooses a track for this moment, or says why there is none.
    fn decide(&self, now: Duration, before: Option<Before<'_>>) -> Result<Choice, Silence> {
        if self.reading.is_idle(now, &self.config) {
            return Err(Silence::Idle);
        }
        if self.reading.point(now).is_none() {
            return Err(Silence::Reading);
        }
        let scene = self.scene(now);
        let situation = self.situation(now, scene, before);
        // What the person chose needs no analysis.
        if let Some(choice) = situation.locked() {
            return Ok(choice);
        }
        let moment = scene
            .and_then(|scene| self.moment(now, scene))
            .ok_or(Silence::Analysis)?;
        choose_near_border(&situation, &moment).ok_or_else(|| {
            let can_play =
                |track: &Track| situation.is_allowed(track) && situation.source(track).is_some();
            if self.tracks.values().any(can_play) {
                Silence::NoFit
            } else {
                Silence::NoTracks
            }
        })
    }

    /// Goes from the current play to the best track for this moment, or to silence.
    fn follow(&mut self, now: Duration, change: Change, skipped: bool) {
        let (State::Playing(play) | State::Planned(play) | State::Paused(play)) = &self.state
        else {
            return;
        };
        let play = play.clone();
        let sounded = play.repeated + play.sounded(now);
        self.leave(now, false);
        let choice = self.decide(
            now,
            Some(Before {
                track: &play.track,
                soundtrack: play.soundtrack.as_ref(),
                sounded,
                skipped,
            }),
        );
        match choice {
            Ok(choice) => {
                let repeated = if choice.track == play.track {
                    sounded
                } else {
                    Duration::ZERO
                };
                self.start(now, choice, change, repeated);
            }
            Err(silence) => {
                if change != Change::Continuation {
                    self.commands.push(Command::Stop(play.id));
                }
                self.state = State::Waiting(silence);
            }
        }
    }

    fn start(&mut self, now: Duration, choice: Choice, change: Change, repeated: Duration) {
        self.plays += 1;
        let play = Play {
            id: PlayId(self.plays),
            soundtrack: self
                .tracks
                .get(&choice.track)
                .and_then(|track| track.soundtrack.clone()),
            scene: self.scene_start(now),
            track: choice.track,
            source: choice.source,
            reasons: choice.reasons,
            sound: Sound::Starting,
            since: now,
            sounded: Duration::ZERO,
            repeated,
            is_over: false,
        };
        self.commands.push(Command::Play {
            play: play.id,
            track: play.track.clone(),
            source: play.source.clone(),
            from: choice.from,
            change,
        });
        self.state = State::Playing(play);
    }

    /// Compares the state with this moment, after every event and at every wake.
    fn review(&mut self, now: Duration) {
        self.reviewed = now;
        if let State::Playing(play) | State::Planned(play) = &self.state
            && play.sound == Sound::Starting
            && now.saturating_sub(play.since) >= self.config.start_limit
        {
            self.commands.push(Command::Stop(play.id));
            self.fail(now);
        }
        self.visit(now);
        self.explain(now);
        match &self.state {
            State::Off | State::Paused(_) | State::Unavailable(_) => {}
            State::Waiting(_) => match self.decide(now, None) {
                Ok(choice) => self.start(now, choice, Change::Continuation, Duration::ZERO),
                Err(silence) => self.state = State::Waiting(silence),
            },
            State::Playing(play) | State::Planned(play) => {
                let play = play.clone();
                self.compare(now, play);
            }
        }
    }

    /// Changes the track only when the scene changed and the track does not fit the new one.
    fn compare(&mut self, now: Duration, mut play: Play) {
        let Some(start) = self.scene_start(now) else {
            return;
        };
        let is_planned = matches!(self.state, State::Planned(_));
        if !is_planned && play.scene == Some(start) {
            return;
        }
        let situation = self.situation(now, self.scene(now), None);
        let rank = self.fit_here(&play.track, now).map(|(rank, _)| rank);
        let stays = match situation.lock() {
            Some((track, ..)) => track.id == play.track,
            None => {
                rank.is_none_or(|rank| rank >= self.config.least_rank)
                    && !self.waits_for_stand_in(&play.track, now)
            }
        };
        if stays {
            play.scene = Some(start);
            play.reasons = self.reasons_here(&play.track, now);
            self.state = State::Playing(play);
            return;
        }
        if play.sound != Sound::Sounding || play.sounded(now) < self.config.least_play {
            self.state = State::Planned(play);
            return;
        }
        let clashes = rank.is_some_and(|rank| rank < self.config.clash_rank);
        match self.decide(now, None) {
            Ok(choice) => {
                self.leave(now, false);
                self.start(now, choice, Change::Scene, Duration::ZERO);
            }
            Err(Silence::Idle) => self.state = State::Planned(play),
            Err(silence) if clashes => {
                self.leave(now, true);
                self.state = State::Waiting(silence);
            }
            Err(_) => {
                play.scene = Some(start);
                play.reasons = vec![Reason::ToItsEnd];
                self.state = State::Playing(play);
            }
        }
    }
}
