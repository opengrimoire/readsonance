use std::collections::VecDeque;
use std::time::Duration;

use readsonance_director::{Change, PlayId, Signal};

use crate::level::{Ramp, limit};

/// One moment of stereo sound.
pub type Frame = [f32; 2];

/// Sound that each track keeps ready. It must be longer than [`GIVE_WAY`], so the next track has
/// time to open.
const READY: Duration = Duration::from_secs(6);
/// How long before its end a track asks for the next one.
const GIVE_WAY: Duration = Duration::from_secs(4);
/// The sound that a track needs before it starts, so it does not stop at once.
const FIRST: Duration = Duration::from_millis(500);
/// How long a track can miss sound before the director hears about it.
const PATIENCE: Duration = Duration::from_secs(1);

/// The changes of level.
const CONTINUATION: Duration = Duration::from_secs(4);
const SCENE: Duration = Duration::from_secs(6);
const PERSON: Duration = Duration::from_secs(1);
/// The start of a track from its middle, with nothing before it.
const MIDDLE: Duration = Duration::from_secs(2);
/// The end of the music without another track.
const LEAVE: Duration = Duration::from_secs(3);
/// Only long enough to hide the edge of the sound.
const EDGE: Duration = Duration::from_millis(40);

/// What a track says when the engine asks for sound.
#[derive(Clone, Debug, PartialEq)]
pub enum Fed {
    /// The next sound, at the rate of the engine.
    Sound(Vec<Frame>),
    /// Nothing is ready now.
    Late,
    /// The track has no more sound.
    End,
    /// The file does not work.
    Failed,
}

/// Gives the sound of one track. It never waits.
pub trait Feed {
    /// The next part. After [`Fed::End`] or [`Fed::Failed`], the engine does not ask again.
    fn next(&mut self) -> Fed;
}

/// Mixes the tracks: fades, pauses, volume and equal loudness.
pub struct Engine<F> {
    rate: u32,
    /// The newest one is the last. The others are leaving.
    decks: Vec<Deck<F>>,
    pause: Ramp,
    volume: Ramp,
    signals: Vec<(PlayId, Signal)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// It has no sound yet. The tracks before it still play.
    Opening(Change),
    Sounding,
    /// It should sound, but its sound is late.
    Holding,
    /// Another track replaces it, or the music stops.
    Leaving,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Open,
    Ended,
    Failed,
}

struct Deck<F> {
    play: PlayId,
    feed: F,
    source: Source,
    stage: Stage,
    sound: VecDeque<Vec<Frame>>,
    /// Frames of the first block that already played.
    used: usize,
    ready: usize,
    played: usize,
    missing: usize,
    gain: f32,
    is_middle: bool,
    level: Ramp,
    has_asked: bool,
}

impl<F: Feed> Deck<F> {
    /// Takes what the feed has, up to a limit.
    fn fill(&mut self, limit: usize) {
        while self.source == Source::Open && self.ready < limit {
            match self.feed.next() {
                Fed::Sound(block) => {
                    self.ready += block.len();
                    if !block.is_empty() {
                        self.sound.push_back(block);
                    }
                }
                Fed::Late => break,
                Fed::End => self.source = Source::Ended,
                Fed::Failed => self.source = Source::Failed,
            }
        }
    }

    fn next_frame(&mut self) -> Option<Frame> {
        let block = self.sound.front()?;
        let frame = block[self.used];
        self.used += 1;
        if self.used == block.len() {
            self.sound.pop_front();
            self.used = 0;
        }
        self.ready -= 1;
        self.played += 1;
        Some(frame)
    }

    fn is_empty(&self) -> bool {
        self.source != Source::Open && self.ready == 0
    }

    fn is_opening(&self) -> bool {
        matches!(self.stage, Stage::Opening(_))
    }
}

impl<F: Feed> Engine<F> {
    /// An engine without sound, for an output with this rate.
    pub fn new(rate: u32, volume: f32) -> Self {
        Self {
            rate,
            decks: Vec::new(),
            pause: Ramp::at(1.0),
            volume: Ramp::at(volume),
            signals: Vec::new(),
        }
    }

    /// Samples in a second of one channel.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    fn frames(&self, time: Duration) -> usize {
        (time.as_secs_f64() * f64::from(self.rate)) as usize
    }

    /// Plays a track after the current one. The current one stays until the new one has sound.
    ///
    /// `gain` makes the tracks equally loud, and `is_middle` says that the sound does not start at
    /// the start of the track.
    pub fn play(&mut self, play: PlayId, feed: F, gain: f32, is_middle: bool, change: Change) {
        if self.is_paused() {
            self.decks.clear();
            self.pause = Ramp::at(1.0);
        }
        self.decks.retain(|deck| !deck.is_opening());
        self.decks.push(Deck {
            play,
            feed,
            source: Source::Open,
            stage: Stage::Opening(change),
            sound: VecDeque::new(),
            used: 0,
            ready: 0,
            played: 0,
            missing: 0,
            gain,
            is_middle,
            level: Ramp::at(0.0),
            has_asked: false,
        });
        self.pause.move_to(1.0, self.frames(EDGE));
    }

    /// Stops every track without a jump. They keep their place.
    pub fn pause(&mut self, play: PlayId) {
        if !self.is_current(play) {
            return;
        }
        if self.is_silent() {
            // No sound can hide the end of the level change.
            self.pause = Ramp::at(0.0);
        } else {
            self.pause.move_to(0.0, self.frames(EDGE));
        }
    }

    /// Continues after a pause.
    pub fn resume(&mut self, play: PlayId) {
        if self.is_current(play) {
            self.pause.move_to(1.0, self.frames(EDGE));
        }
    }

    /// Lets the music fade out.
    pub fn stop(&mut self, play: PlayId) {
        if !self.is_current(play) {
            return;
        }
        if self.is_paused() {
            self.decks.clear();
            return;
        }
        self.decks.retain(|deck| !deck.is_opening());
        self.leave(self.frames(LEAVE));
    }

    /// The volume that the person chose, from 0 to 1.
    pub fn set_volume(&mut self, volume: f32) {
        self.volume.move_to(volume, self.frames(EDGE));
    }

    /// The current track and how much of it played since [`Engine::play`].
    pub fn current(&self) -> Option<(PlayId, Duration)> {
        let deck = self.decks.last()?;
        let seconds = deck.played as f64 / f64::from(self.rate);
        (deck.stage != Stage::Leaving).then(|| (deck.play, Duration::from_secs_f64(seconds)))
    }

    /// What happened since the last time.
    pub fn take_signals(&mut self) -> Vec<(PlayId, Signal)> {
        std::mem::take(&mut self.signals)
    }

    /// Whether every sound waits for the person.
    pub fn is_paused(&self) -> bool {
        self.pause.is_closed()
    }

    /// Whether no track is there.
    pub fn is_empty(&self) -> bool {
        self.decks.is_empty()
    }

    /// Whether nothing sounds now, because no track is there, all of them wait for the person, or
    /// the only one opens.
    pub fn is_silent(&self) -> bool {
        self.is_paused() || self.decks.iter().all(Deck::is_opening)
    }

    fn is_current(&self, play: PlayId) -> bool {
        self.decks.last().is_some_and(|deck| deck.play == play)
    }

    /// Fades out every track that already sounds.
    fn leave(&mut self, frames: usize) {
        for deck in &mut self.decks {
            if deck.is_opening() {
                continue;
            }
            // The fade ends with the sound of the track, so it never stops in the middle.
            let left = if deck.source == Source::Open {
                frames
            } else {
                frames.min(deck.ready)
            };
            deck.stage = Stage::Leaving;
            deck.level.leave(left);
        }
    }

    /// Takes ready sound and starts a track that has enough. Call it often, also before the first
    /// sound.
    pub fn prepare(&mut self) {
        if self.is_paused() {
            return;
        }
        let (ready, first) = (self.frames(READY), self.frames(FIRST));
        for deck in &mut self.decks {
            deck.fill(ready);
        }
        let Some(newest) = self.decks.last() else {
            return;
        };
        let Stage::Opening(change) = newest.stage else {
            return;
        };
        let (play, is_middle) = (newest.play, newest.is_middle);
        if newest.source != Source::Open && newest.ready == 0 {
            // Nothing comes, so the track before leaves slowly while the director chooses again.
            self.decks.pop();
            self.leave(self.frames(SCENE));
            self.signals.push((play, Signal::Failed));
        } else if newest.source != Source::Open || newest.ready >= first {
            let fade = match change {
                Change::Continuation => CONTINUATION,
                Change::Scene => SCENE,
                Change::Person => PERSON,
            };
            let is_alone = self.decks.len() == 1;
            let rise = match (is_alone, is_middle) {
                (false, _) => fade,
                (true, true) => MIDDLE,
                (true, false) => EDGE,
            };
            self.leave(self.frames(fade));
            let rise = self.frames(rise);
            if let Some(newest) = self.decks.last_mut() {
                newest.stage = Stage::Sounding;
                newest.level.move_to(1.0, rise);
                self.signals.push((play, Signal::Sounding));
            }
        }
    }

    /// Mixes the next sound. It is silent when a track is late or nothing plays.
    pub fn mix(&mut self, output: &mut [Frame]) {
        self.prepare();
        for frame in output.iter_mut() {
            *frame = self.next_frame();
        }
        self.report();
        self.decks.retain(|deck| {
            deck.is_opening()
                || !(deck.is_empty() || deck.stage == Stage::Leaving && deck.level.is_closed())
        });
    }

    fn next_frame(&mut self) -> Frame {
        if self.pause.is_closed() {
            return [0.0; 2];
        }
        let mut sum = [0.0; 2];
        for deck in &mut self.decks {
            if deck.is_opening() {
                continue;
            }
            // The level moves on without sound too, so a late track can still leave.
            let level = deck.level.next() * deck.gain;
            let Some(frame) = deck.next_frame() else {
                deck.missing += 1;
                continue;
            };
            deck.missing = 0;
            sum[0] += frame[0] * level;
            sum[1] += frame[1] * level;
        }
        let level = self.pause.next() * self.volume.next();
        limit(sum).map(|sample| sample * level)
    }

    /// Tells the director about the current track.
    fn report(&mut self) {
        let (patience, give_way) = (self.frames(PATIENCE), self.frames(GIVE_WAY));
        let Some(deck) = self.decks.last_mut() else {
            return;
        };
        match deck.stage {
            Stage::Sounding if deck.missing >= patience && deck.source == Source::Open => {
                deck.stage = Stage::Holding;
                self.signals.push((deck.play, Signal::Holding));
            }
            Stage::Holding if deck.missing == 0 => {
                deck.stage = Stage::Sounding;
                self.signals.push((deck.play, Signal::Sounding));
            }
            _ => {}
        }
        let is_leaving = deck.is_opening() || deck.stage == Stage::Leaving;
        if !is_leaving && !deck.has_asked && deck.ready <= give_way {
            let signal = match deck.source {
                Source::Open => return,
                Source::Ended => Signal::Ended,
                Source::Failed => Signal::Failed,
            };
            deck.has_asked = true;
            self.signals.push((deck.play, signal));
        }
    }
}
