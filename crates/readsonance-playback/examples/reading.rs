//! A false app for the tests of the extension: a person reads a book, and the music plays in a real
//! browser.
//!
//! It takes a home folder, the native host, the folder of the extension, and a video for each scene
//! of the book. It reads one order from each line of its input, and writes what happens. Its clock
//! can skip the time that the person reads.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "this program is only for tests"
)]

#[path = "../tests/reading/mod.rs"]
#[allow(dead_code, reason = "another test uses the rest")]
mod reading;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use readsonance_browser::{Browser, Kind, Setup, System};
use readsonance_director::SourceKind;
use readsonance_playback::{FromTab, Input, Order, View, order_for_tab};
use tokio::io::{AsyncBufReadExt, BufReader, stdin};
use tokio::sync::mpsc::unbounded_channel;
use tokio::time::sleep;

use reading::{Music, Reading};

/// How often the program looks at the clock.
const TICK: Duration = Duration::from_millis(50);

/// The person, the conductor and the tab.
struct Room {
    reading: Reading,
    browser: Browser,
    begin: Instant,
    /// Time that nobody waited for.
    skipped: Duration,
    /// When the conductor needs the clock again.
    wake: Option<Duration>,
    view: Option<View>,
}

impl Room {
    fn now(&self) -> Duration {
        self.begin.elapsed() + self.skipped
    }

    fn handle(&mut self, input: Input) {
        let orders = self.reading.conductor.handle(self.now(), input);
        self.obey(orders);
    }

    /// Does what the time asks for, when the clock passed the moment that the conductor gave.
    fn tick(&mut self) {
        let now = self.now();
        if self.wake.is_some_and(|wake| wake <= now) {
            let orders = self.reading.conductor.tick(now);
            self.obey(orders);
        }
    }

    fn obey(&mut self, orders: Vec<(SourceKind, Order)>) {
        self.wake = self.reading.conductor.wake(self.now());
        let view = self.reading.conductor.view(self.now());
        for (_, order) in orders {
            if let (Order::Play(start), Some(track)) = (&order, &view.track) {
                println!("Play {} {:?}", track.title, start.change);
            }
            if let Some(order) = order_for_tab(order) {
                self.browser.order(order);
            }
        }
        if self.view.as_ref() != Some(&view) {
            println!("View {}", serde_json::to_string(&view.status).unwrap());
            self.view = Some(view);
        }
    }

    fn follow(&mut self, line: &str) {
        let words: Vec<_> = line.split(' ').collect();
        match words[..] {
            ["begin"] => println!("Mark {}", self.browser.begin().unwrap().as_str()),
            ["show", chapter] => {
                let screen = (chapter.parse().unwrap(), 0);
                let orders = self.reading.show(self.now(), screen);
                self.obey(orders);
            }
            ["skip", seconds] => self.skipped += Duration::from_secs(seconds.parse().unwrap()),
            ["pause"] => self.handle(Input::Pause),
            ["resume"] => self.handle(Input::Resume),
            _ => panic!("unknown order: {line}"),
        }
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let mut arguments = std::env::args().skip(1);
    let mut path = || PathBuf::from(arguments.next().unwrap());
    let (home, host, extension) = (path(), path(), path());
    let music: Vec<_> = arguments
        .enumerate()
        .map(|(scene, video)| Music {
            title: format!("Part {}", char::from(b'a' + u8::try_from(scene).unwrap())),
            scene,
            video,
            has_file: false,
        })
        .collect();
    let system = System::Linux {
        config: home.join("config"),
        programs: vec![home.join("bin")],
        home: home.clone(),
    };
    let folder = home.join("data");
    let setup = Setup::prepare(system, &folder, &host, &extension).unwrap();
    setup.connect(Kind::Chromium).unwrap();
    let (send, mut reports) = unbounded_channel();
    let tell = move |report| {
        println!("{report:?}");
        // The receiver only goes away at the end.
        let _ = send.send(report);
    };
    let browser = Browser::start(&folder, tell, |_| {}).unwrap();
    let begin = Instant::now();
    let players = [SourceKind::Files];
    let mut room = Room {
        reading: Reading::start(&home.join("book"), &music, &players, Duration::ZERO).await,
        browser,
        begin,
        skipped: Duration::ZERO,
        wake: None,
        view: None,
    };
    println!("Ready");

    let mut lines = BufReader::new(stdin()).lines();
    loop {
        tokio::select! {
            line = lines.next_line() => match line.unwrap() {
                Some(line) => room.follow(&line),
                None => return,
            },
            Some(report) = reports.recv() => match FromTab::from(report) {
                FromTab::Input(input) => room.handle(input),
                FromTab::Unavailable(play) => panic!("the video of {play:?} is not there"),
            },
            () = sleep(TICK) => {}
        }
        room.tick();
    }
}
