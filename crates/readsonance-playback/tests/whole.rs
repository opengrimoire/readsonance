//! The whole way of a book, from its file to the orders for the players. A made clock and players
//! that nobody hears let a person read three scenes in a moment.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test stops at the first surprise"
)]

mod reading;

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use readsonance_director::{Aspect, Change, PlayId, Reason, Signal, SourceKind, Status};
use readsonance_playback::{Order, Start};

use reading::{FILE_SECONDS, Music, Reading, SCENES, function};

const SECOND: Duration = Duration::from_secs(1);
/// How long the person looks at one screen: about 250 words per minute.
const SCREEN_TIME: Duration = Duration::from_secs(45);
/// Tracks for each scene. The person reads a scene for longer than two of them.
const TRACKS: usize = 3;

/// A play that a player got.
#[derive(Debug)]
struct Played {
    /// The chapter on the screen at that moment.
    chapter: usize,
    /// The scene that the track was made for.
    scene: usize,
    kind: SourceKind,
    change: Change,
    reasons: Vec<Reason>,
}

/// The person, the players and the clock.
struct Room {
    reading: Reading,
    music: Vec<Music>,
    now: Duration,
    chapter: usize,
    /// What the players will tell, and when.
    news: BTreeMap<Duration, (SourceKind, PlayId, Signal)>,
    /// What each player plays.
    sounding: BTreeMap<SourceKind, PlayId>,
    silence: Duration,
    plays: Vec<Played>,
}

impl Room {
    async fn new(name: &str, players: &[SourceKind], has_file: fn(usize) -> bool) -> Self {
        let music: Vec<_> = (0..SCENES * TRACKS)
            .map(|number| Music {
                title: format!("Part {}", char::from(b'a' + u8::try_from(number).unwrap())),
                scene: number / TRACKS,
                video: format!("video-{number:0>5}"),
                has_file: has_file(number / TRACKS),
            })
            .collect();
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("whole-{name}"));
        let now = Duration::from_secs(100_000);
        Self {
            reading: Reading::start(&root, &music, players, now).await,
            music,
            now,
            chapter: 0,
            news: BTreeMap::new(),
            sounding: BTreeMap::new(),
            silence: Duration::ZERO,
            plays: Vec::new(),
        }
    }

    /// Reads the book from the first to the last screen, and gives the time that it took.
    fn read(&mut self) -> Duration {
        let start = self.now;
        let mut turned = Duration::ZERO;
        for screen in self.reading.screens() {
            if screen.0 as usize != self.chapter || turned.is_zero() {
                self.chapter = screen.0 as usize;
                turned = self.now;
            }
            let orders = self.reading.show(self.now, screen);
            self.obey(orders);
            self.wait(SCREEN_TIME);
            // A track sounds for 90 seconds before another one replaces it.
            if self.now - turned > Duration::from_secs(120) {
                let last = self.plays.last().unwrap();
                assert!(last.scene >= self.chapter, "{last:?} still sounds");
            }
        }
        self.now - start
    }

    fn wait(&mut self, time: Duration) {
        let end = self.now + time;
        loop {
            let news = self.news.keys().next().copied();
            let wake = self.reading.conductor.wake(self.now);
            let next = news.into_iter().chain(wake).chain([end]).min().unwrap();
            if self.sounding.is_empty() {
                self.silence += next - self.now;
            }
            self.now = next;
            let orders = if news == Some(next) {
                let (kind, play, signal) = self.news.pop_first().unwrap().1;
                match signal {
                    Signal::Sounding => self.sounding.insert(kind, play),
                    _ => self.sounding.remove(&kind),
                };
                let input = readsonance_playback::Input::Heard(play, signal);
                self.reading.conductor.handle(next, input)
            } else if wake == Some(next) {
                self.reading.conductor.tick(next)
            } else {
                return;
            };
            self.obey(orders);
            assert!(self.sounding.len() <= 1, "two tracks sound");
        }
    }

    /// Does what the players would do.
    fn obey(&mut self, orders: Vec<(SourceKind, Order)>) {
        for (kind, order) in orders {
            match order {
                Order::Play(start) => self.play(kind, &start),
                Order::Stop(play) => {
                    self.news.retain(|_, (_, other, _)| *other != play);
                    self.sounding.retain(|_, other| *other != play);
                }
                Order::Volume(_) => {}
                Order::Pause(_) | Order::Resume(_) | Order::Check => {
                    panic!("nobody asked for {order:?}")
                }
            }
        }
    }

    fn play(&mut self, kind: SourceKind, start: &Start) {
        let view = self.reading.conductor.view(self.now);
        let Status::Playing(playing) = view.status else {
            panic!("a player got a track in {:?}", view.status);
        };
        assert_eq!((playing.play, &playing.source), (start.play, &start.source));
        let title = view.track.unwrap().title;
        let scene = self.music.iter().find(|music| music.title == title);
        self.plays.push(Played {
            chapter: self.chapter,
            scene: scene.unwrap().scene,
            kind,
            change: start.change,
            reasons: playing.reasons,
        });
        // One player plays one track.
        self.news.retain(|_, (other, _, _)| *other != kind);
        let begin = self.now
            + if kind == SourceKind::Files {
                SECOND
            } else {
                3 * SECOND
            };
        let end = begin + FILE_SECONDS * SECOND - start.from;
        self.news
            .insert(begin, (kind, start.play, Signal::Sounding));
        self.news.insert(end, (kind, start.play, Signal::Ended));
    }
}

/// Reads the whole book and checks what is the same with any music. `kinds` says which player each
/// scene needs.
async fn reads_with_music(
    name: &str,
    players: &[SourceKind],
    has_file: fn(usize) -> bool,
    kinds: [SourceKind; SCENES],
) {
    let mut room = Room::new(name, players, has_file).await;
    let starts: Vec<_> = room
        .reading
        .sheet
        .scenes
        .iter()
        .map(|scene| scene.start.section)
        .collect();
    assert_eq!(starts, [0, 1, 2], "each chapter is a scene");
    let time = room.read();

    let plays = &room.plays;
    for played in plays {
        assert_eq!(played.kind, kinds[played.scene], "{played:?}");
        let why = Reason::Fits(Aspect::Function(function(played.scene)));
        assert!(played.reasons.contains(&why), "{played:?}");
        // Near the end of a scene, a new track is already for the next one.
        let ahead = played.scene.checked_sub(played.chapter);
        assert!(ahead.is_some_and(|scenes| scenes <= 1), "{played:?}");
    }
    // A track ends, or the scene changes while it sounds.
    let changes = plays.iter().map(|played| played.change);
    let expected = {
        use Change::{Continuation, Scene};
        [
            Continuation,
            Continuation,
            Scene,
            Continuation,
            Scene,
            Continuation,
        ]
    };
    assert!(changes.eq(expected), "{plays:#?}");
    assert!(
        room.silence * 10 <= time,
        "{:?} without music",
        room.silence
    );
}

#[tokio::test]
async fn a_book_with_only_local_files() {
    use SourceKind::Files;
    reads_with_music("files", &[Files], |_| true, [Files; SCENES]).await;
}

#[tokio::test]
async fn a_book_with_only_youtube() {
    use SourceKind::{Files, Youtube};
    // A computer can play files, but this person has none.
    reads_with_music("youtube", &[Files, Youtube], |_| false, [Youtube; SCENES]).await;
}

#[tokio::test]
async fn a_book_with_files_and_youtube() {
    use SourceKind::{Files, Youtube};
    let kinds = [Files, Youtube, Files];
    reads_with_music("both", &[Files, Youtube], |scene| scene != 1, kinds).await;
}
