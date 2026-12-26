//! Mixes made sounds and reads every sample.

use std::cell::Cell;
use std::collections::VecDeque;
use std::rc::Rc;

use readsonance_director::{Change, PlayId, Signal};
use readsonance_playback::{Engine, Fed, Feed, Frame};

const RATE: u32 = 1_000;
const BLOCK: usize = 100;

/// A constant sound of some seconds. It can start late, stop in the middle and break.
struct Script {
    parts: VecDeque<Fed>,
    is_ready: Rc<Cell<bool>>,
}

impl Feed for Script {
    fn next(&mut self) -> Fed {
        if self.is_ready.get() {
            self.parts.pop_front().unwrap_or(Fed::Late)
        } else {
            Fed::Late
        }
    }
}

fn flat(seconds: usize, frame: Frame, end: Fed) -> Script {
    let blocks = seconds * RATE as usize / BLOCK;
    let sound = (0..blocks).map(|_| Fed::Sound(vec![frame; BLOCK]));
    Script {
        parts: sound.chain([end]).collect(),
        is_ready: Rc::new(Cell::new(true)),
    }
}

/// A track on the left side, and one on the right side, so a test can tell them apart.
fn left(seconds: usize) -> Script {
    flat(seconds, [0.5, 0.0], Fed::End)
}

fn right(seconds: usize) -> Script {
    flat(seconds, [0.0, 0.5], Fed::End)
}

struct Test {
    engine: Engine<Script>,
    signals: Vec<(u64, Signal)>,
    last: Frame,
    /// The largest change between two frames.
    jump: f32,
}

impl Test {
    fn new() -> Self {
        Self {
            engine: Engine::new(RATE, 1.0),
            signals: Vec::new(),
            last: [0.0; 2],
            jump: 0.0,
        }
    }

    fn play(&mut self, id: u64, feed: Script, change: Change) -> &mut Self {
        self.engine.play(PlayId(id), feed, 1.0, false, change);
        self
    }

    /// Mixes some seconds and gives them back.
    fn hear(&mut self, seconds: f64) -> Vec<Frame> {
        let mut sound = Vec::new();
        while sound.len() < (seconds * f64::from(RATE)) as usize {
            let mut block = vec![[9.0; 2]; 20];
            self.engine.mix(&mut block);
            let signals = self.engine.take_signals();
            self.signals
                .extend(signals.into_iter().map(|(play, signal)| (play.0, signal)));
            sound.extend(block);
        }
        for frame in &sound {
            for (now, before) in frame.iter().zip(self.last) {
                self.jump = self.jump.max((now - before).abs());
            }
            self.last = *frame;
        }
        sound
    }

    fn signals(&mut self) -> Vec<(u64, Signal)> {
        std::mem::take(&mut self.signals)
    }
}

#[test]
fn a_track_asks_for_the_next_one_before_its_end() {
    let mut test = Test::new();
    test.play(1, left(20), Change::Continuation);
    let sound = test.hear(15.9);
    assert_eq!(sound[100], [0.5, 0.0], "the start is quick");
    assert_eq!(test.signals(), [(1, Signal::Sounding)]);
    test.hear(0.2);
    assert_eq!(test.signals(), [(1, Signal::Ended)]);

    // Nobody answers, so it plays to its end.
    let rest = test.hear(4.5);
    assert_eq!(rest[3_800], [0.5, 0.0]);
    assert_eq!(rest[4_000], [0.0; 2]);
    assert!(test.engine.is_empty() && test.signals().is_empty());
}

#[test]
fn a_very_short_track_starts_before_it_ends() {
    let mut test = Test::new();
    test.play(1, left(1), Change::Continuation).hear(2.0);
    assert_eq!(test.signals(), [(1, Signal::Sounding), (1, Signal::Ended)]);
}

#[test]
fn a_cross_fade_keeps_the_power_and_never_jumps() {
    for (change, seconds) in [
        (Change::Continuation, 4.0),
        (Change::Scene, 6.0),
        (Change::Person, 1.0),
    ] {
        let mut test = Test::new();
        test.play(1, left(60), Change::Continuation).hear(10.0);
        test.jump = 0.0;
        let sound = test.play(2, right(60), change).hear(seconds + 0.5);
        for [one, two] in &sound {
            assert!((one.hypot(*two) - 0.5).abs() < 0.002, "{change:?}");
        }
        assert_eq!(sound.last(), Some(&[0.0, 0.5]));
        assert!(test.jump < 0.5 * 1.6 / (seconds * 1_000.0) as f32 + 1e-4);
        assert_eq!(test.engine.current().map(|(play, _)| play), Some(PlayId(2)));
    }
}

#[test]
fn a_fade_over_the_end_uses_the_time_that_is_left() {
    let mut test = Test::new();
    test.play(1, left(10), Change::Continuation).hear(8.0);
    test.play(2, right(20), Change::Continuation);
    let sound = test.hear(2.0);
    assert!(sound[1_000][0] > 0.2, "it is still there");
    assert!(sound[1_980][0] < 0.02, "it does not stop in the middle");
    assert!(test.jump < 0.03);
}

#[test]
fn the_track_before_stays_until_the_new_one_has_sound() {
    let mut test = Test::new();
    test.play(1, left(60), Change::Continuation).hear(5.0);
    let slow = right(60);
    slow.is_ready.set(false);
    let ready = slow.is_ready.clone();
    let sound = test.play(2, slow, Change::Person).hear(3.0);
    assert!(sound.iter().all(|frame| *frame == [0.5, 0.0]));
    ready.set(true);
    assert_eq!(test.hear(1.5).last(), Some(&[0.0, 0.5]));
    assert_eq!(
        test.signals(),
        [(1, Signal::Sounding), (2, Signal::Sounding)]
    );
}

#[test]
fn a_change_during_a_change_never_jumps() {
    let mut test = Test::new();
    test.play(1, left(60), Change::Continuation).hear(5.0);
    test.play(2, right(60), Change::Scene).hear(2.0);
    test.play(3, left(60), Change::Person);
    let sound = test.hear(1.1);
    assert_eq!(sound.last(), Some(&[0.5, 0.0]), "both leave quickly");
    assert!(test.jump < 0.03, "{}", test.jump);
}

#[test]
fn a_file_that_does_not_open_lets_the_track_before_leave() {
    let mut test = Test::new();
    test.play(1, left(60), Change::Continuation).hear(5.0);
    test.signals();
    test.play(2, flat(0, [0.0; 2], Fed::Failed), Change::Scene);
    let sound = test.hear(7.0);
    assert_eq!(test.signals(), [(2, Signal::Failed)]);
    assert!(sound[1_000][0] > 0.3 && sound[6_100] == [0.0; 2]);
    assert!(test.jump < 0.03 && test.engine.is_empty());
}

#[test]
fn a_file_that_breaks_plays_what_it_has() {
    let mut test = Test::new();
    test.play(1, flat(5, [0.5, 0.0], Fed::Failed), Change::Continuation);
    let sound = test.hear(5.5);
    assert_eq!(test.signals(), [(1, Signal::Sounding), (1, Signal::Failed)]);
    assert_eq!(sound[4_900], [0.5, 0.0]);
}

#[test]
fn a_pause_holds_every_track_in_its_place() {
    let mut test = Test::new();
    test.play(1, left(60), Change::Continuation).hear(5.0);
    test.play(2, right(60), Change::Scene).hear(3.0);
    let before = test.last;
    test.engine.pause(PlayId(2));
    test.hear(0.1);
    assert!(test.engine.is_paused() && test.engine.is_silent());
    let place = test.engine.current();
    assert!(test.hear(30.0).iter().all(|frame| *frame == [0.0; 2]));
    assert_eq!(test.engine.current(), place);

    test.engine.resume(PlayId(2));
    let after = test.hear(0.1)[60];
    assert!((after[0] - before[0]).abs() < 0.03 && (after[1] - before[1]).abs() < 0.03);
    assert!(test.jump < 0.05, "{}", test.jump);
}

#[test]
fn a_pause_before_the_first_sound_is_silent() {
    let mut test = Test::new();
    test.play(1, left(60), Change::Continuation);
    test.engine.pause(PlayId(1));
    assert!(test.hear(1.0).iter().all(|frame| *frame == [0.0; 2]));
    assert!(test.signals().is_empty());
    test.engine.resume(PlayId(1));
    assert_eq!(test.hear(1.0).last(), Some(&[0.5, 0.0]));
}

#[test]
fn buttons_for_another_track_do_nothing() {
    let mut test = Test::new();
    test.play(2, left(60), Change::Continuation).hear(1.0);
    test.engine.pause(PlayId(1));
    test.engine.stop(PlayId(1));
    assert_eq!(test.hear(4.0).last(), Some(&[0.5, 0.0]));
}

#[test]
fn a_stop_fades_out_and_is_immediate_while_paused() {
    let mut test = Test::new();
    test.play(1, left(60), Change::Continuation).hear(1.0);
    test.engine.stop(PlayId(1));
    assert!(test.engine.current().is_none());
    let sound = test.hear(3.1);
    assert!(sound[1_000][0] > 0.3 && test.jump < 0.03);
    assert!(test.engine.is_empty());

    test.play(2, left(60), Change::Continuation).hear(1.0);
    test.engine.pause(PlayId(2));
    test.hear(0.1);
    test.engine.stop(PlayId(2));
    assert!(test.engine.is_empty());
    let sound = test.play(3, right(60), Change::Person).hear(1.0);
    assert_eq!(
        sound.last(),
        Some(&[0.0, 0.5]),
        "a new track ends the pause"
    );
}

#[test]
fn late_sound_is_silence_and_the_director_hears_about_it() {
    let mut test = Test::new();
    let feed = left(60);
    let ready = feed.is_ready.clone();
    test.play(1, feed, Change::Continuation).hear(1.0);
    ready.set(false);
    assert_eq!(test.hear(7.5).last(), Some(&[0.0; 2]));
    assert_eq!(
        test.signals(),
        [(1, Signal::Sounding), (1, Signal::Holding)]
    );
    ready.set(true);
    assert_eq!(test.hear(0.1).last(), Some(&[0.5, 0.0]));
    assert_eq!(test.signals(), [(1, Signal::Sounding)]);

    // A track without sound can still leave.
    ready.set(false);
    test.hear(7.5);
    test.engine.stop(PlayId(1));
    test.hear(3.1);
    assert!(test.engine.is_empty());
}

#[test]
fn the_volume_moves_without_a_jump() {
    let mut test = Test::new();
    test.play(1, left(60), Change::Continuation).hear(1.0);
    test.engine.set_volume(0.2);
    let last = test.hear(0.1).last().copied().unwrap_or_default();
    assert!((last[0] - 0.1).abs() < 1e-4 && test.jump < 0.05);
}

#[test]
fn a_track_from_its_middle_rises_slowly() {
    let mut test = Test::new();
    test.engine
        .play(PlayId(1), left(60), 1.0, true, Change::Continuation);
    let sound = test.hear(2.1);
    assert!((0.3..0.4).contains(&sound[1_000][0]) && test.jump < 0.01);
    assert_eq!(sound.last(), Some(&[0.5, 0.0]));
}
