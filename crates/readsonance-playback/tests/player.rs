//! Plays real files through an output that the test reads by hand.

#![allow(clippy::unwrap_used, reason = "a test stops at the first surprise")]

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

use readsonance_director::{Change, PlayId};
use readsonance_playback::{Device, FilePlayer, Lost, Output, OutputError, Report, Request, Tap};

/// Long enough for a very busy computer.
const DEADLINE: Duration = Duration::from_secs(30);

/// What the made output does, and what it got.
#[derive(Default)]
struct Room {
    /// The rate and the channels of the next output, or nothing without a device.
    next: Option<(u32, usize)>,
    /// The library of the output has an error.
    panics: bool,
    tap: Option<(Tap, usize)>,
    lost: Option<Lost>,
}

#[derive(Clone, Default)]
struct MadeOutput(Arc<Mutex<Room>>);

struct MadeDevice {
    rate: u32,
    channels: usize,
    room: Arc<Mutex<Room>>,
}

impl Output for MadeOutput {
    fn open(&mut self, lost: Lost) -> Result<Box<dyn Device>, OutputError> {
        assert!(!self.0.lock().unwrap().panics, "a panic of the test");
        let mut room = self.0.lock().unwrap();
        let (rate, channels) = room.next.ok_or(OutputError("nothing".to_owned()))?;
        room.lost = Some(lost);
        Ok(Box::new(MadeDevice {
            rate,
            channels,
            room: self.0.clone(),
        }))
    }
}

impl Device for MadeDevice {
    fn rate(&self) -> u32 {
        self.rate
    }

    fn channels(&self) -> usize {
        self.channels
    }

    fn play(&mut self, tap: Tap) {
        self.room.lock().unwrap().tap = Some((tap, self.channels));
    }
}

impl Drop for MadeDevice {
    fn drop(&mut self) {
        self.room.lock().unwrap().tap = None;
    }
}

struct Test {
    player: FilePlayer,
    output: MadeOutput,
    reports: Receiver<Report>,
    /// The moments with sound. A slow computer puts silence between them.
    heard: Vec<Vec<f32>>,
    said: Vec<String>,
}

impl Test {
    fn new(next: Option<(u32, usize)>) -> Self {
        let output = MadeOutput::default();
        output.0.lock().unwrap().next = next;
        let (sender, reports) = channel();
        let player = FilePlayer::start(output.clone(), move |report| {
            let _ = sender.send(report);
        })
        .unwrap();
        Self {
            player,
            output,
            reports,
            heard: Vec::new(),
            said: Vec::new(),
        }
    }

    fn play(&self, id: u64, name: &str, from: f64) {
        self.player.play(Request {
            play: PlayId(id),
            path: sounds().join(name),
            from: Duration::from_secs_f64(from),
            volume: Some(-23.0),
            change: Change::Person,
        });
    }

    /// Listens until something is true.
    fn until(&mut self, what: &str, is_true: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !is_true(self) {
            assert!(start.elapsed() < DEADLINE, "{what}: {:?}", self.said);
            self.said.extend(self.reports.try_iter().map(name));
            if let Some((tap, channels)) = &mut self.output.0.lock().unwrap().tap {
                for _ in 0..480 {
                    let moment: Vec<f32> = tap.by_ref().take(*channels).collect();
                    if moment.iter().any(|sample| *sample != 0.0) {
                        self.heard.push(moment);
                    }
                }
            }
            sleep(Duration::from_millis(1));
        }
    }

    fn until_said(&mut self, what: &str) {
        self.until(what, |test| test.said.iter().any(|said| said == what));
    }

    fn is_open(&self) -> bool {
        self.output.0.lock().unwrap().tap.is_some()
    }
}

fn name(report: Report) -> String {
    match report {
        Report::Signal(PlayId(id), signal) => format!("{id} {signal:?}"),
        Report::Broken(PlayId(id), _) => format!("{id} broken"),
        Report::Output(Ok(())) => "output".to_owned(),
        Report::Output(Err(_)) => "no output".to_owned(),
    }
}

fn sounds() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/sounds")
}

/// The tone of one channel, from the times that it crosses zero.
fn tone(heard: &[Vec<f32>], channel: usize, rate: u32) -> f64 {
    let crossings = heard
        .windows(2)
        .filter(|pair| pair[0][channel] < 0.0 && pair[1][channel] >= 0.0)
        .count();
    crossings as f64 * f64::from(rate) / heard.len() as f64
}

#[test]
fn a_file_plays_at_the_rate_of_the_output() {
    for (rate, channels) in [(48_000, 2), (44_100, 6)] {
        let mut test = Test::new(Some((rate, channels)));
        test.play(1, "vorbis.ogg", 0.0);
        test.until_said("1 Ended");
        test.until("the output closes", |test| !test.is_open());
        assert_eq!(test.said, ["1 Sounding", "1 Ended"]);
        let seconds = test.heard.len() as f64 / f64::from(rate);
        assert!((seconds - 3.0).abs() < 0.05, "{seconds} s");
        assert!((tone(&test.heard, 0, rate) - 440.0).abs() < 5.0);
        assert!((tone(&test.heard, 1, rate) - 660.0).abs() < 5.0);
        assert!(test.heard.iter().all(|m| m[2..].iter().all(|s| *s == 0.0)));
    }
}

#[test]
fn one_speaker_gets_both_sides() {
    let mut test = Test::new(Some((44_100, 1)));
    test.play(1, "flac.flac", 2.0);
    test.until("the output closes", |test| {
        test.said.len() == 2 && !test.is_open()
    });
    let seconds = test.heard.len() as f64 / 44_100.0;
    assert!((0.9..1.2).contains(&seconds), "{seconds} s");
}

#[test]
fn a_bad_file_says_why() {
    let mut test = Test::new(Some((48_000, 2)));
    test.play(1, "missing.ogg", 0.0);
    test.until_said("1 Failed");
    assert_eq!(test.said, ["1 broken", "1 Failed"]);
    assert!(test.heard.is_empty());
}

#[test]
fn a_pause_closes_the_output_and_another_one_continues_the_track() {
    let mut test = Test::new(Some((48_000, 2)));
    test.play(1, "vorbis.ogg", 0.0);
    test.until("a second", |test| test.heard.len() > 48_000);
    test.player.pause(PlayId(1));
    test.until("the output closes", |test| !test.is_open());
    let before = test.heard.len() as f64 / 48_000.0;

    test.heard.clear();
    test.output.0.lock().unwrap().next = Some((32_000, 2));
    test.player.resume(PlayId(1));
    test.until("the output opens", Test::is_open);
    test.until("the output closes", |test| !test.is_open());
    let after = test.heard.len() as f64 / 32_000.0;
    assert!(
        (before + after - 3.0).abs() < 0.1,
        "{before} s and {after} s"
    );
    assert!((tone(&test.heard, 0, 32_000) - 440.0).abs() < 10.0);
}

#[test]
fn a_lost_output_is_replaced_and_no_output_is_said() {
    let mut test = Test::new(Some((48_000, 2)));
    test.play(1, "vorbis.ogg", 0.0);
    test.until("a second", |test| test.heard.len() > 48_000);
    sleep(Duration::from_secs(1));
    let lost = test.output.0.lock().unwrap().lost.clone().unwrap();
    test.output.0.lock().unwrap().next = None;
    lost.tell();
    test.until_said("no output");
    assert!(!test.is_open());

    test.said.clear();
    test.play(2, "vorbis.ogg", 0.0);
    test.until_said("no output");
    test.output.0.lock().unwrap().next = Some((48_000, 2));
    test.player.check_output();
    test.until_said("output");
    // A late message of the old output changes nothing.
    lost.tell();
    test.play(3, "vorbis.ogg", 0.0);
    test.until_said("3 Ended");
    assert_eq!(test.said, ["no output", "output", "3 Sounding", "3 Ended"]);
}

#[test]
fn a_panic_of_the_output_is_said_and_the_player_goes_on() {
    let mut test = Test::new(Some((48_000, 2)));
    test.output.0.lock().unwrap().panics = true;
    test.play(1, "vorbis.ogg", 0.0);
    test.until_said("no output");
    test.output.0.lock().unwrap().panics = false;
    test.play(2, "vorbis.ogg", 0.0);
    test.until_said("2 Ended");
    assert_eq!(test.said, ["no output", "output", "2 Sounding", "2 Ended"]);
}

#[test]
fn the_player_ends_while_it_plays() {
    let mut test = Test::new(Some((48_000, 2)));
    test.play(1, "vorbis.ogg", 0.0);
    test.until("sound", |test| !test.heard.is_empty());
    let output = test.output.clone();
    drop(test);
    assert!(output.0.lock().unwrap().tap.is_none());
}
