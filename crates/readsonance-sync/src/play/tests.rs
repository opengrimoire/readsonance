//! Whole devices that play for each other over the loopback address of this computer. The tracks
//! are invented videos, and the test is the browser.

#![allow(clippy::unwrap_used, reason = "a test stops at the first surprise")]

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use readsonance_book::{Limits, Locator};
use readsonance_director::{PlayId, Signal, SourceKind, Status};
use readsonance_library::{BookChoice, SystemTime};
use readsonance_music::catalog::read_catalog;
use readsonance_music::vocabulary::Style;
use readsonance_playback::{Device, Lost, Order, Output, OutputError};
use readsonance_scenes::{CueSheet, Scene};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{sleep, timeout};

use super::*;
use crate::{Event, Network, Options};

/// How long a test waits for something that must happen.
const PATIENCE: Duration = Duration::from_secs(30);
const TIMES: Times = Times {
    beat: Duration::from_millis(200),
    silence: Duration::from_millis(1_000),
    lost: Duration::from_millis(3_000),
    pause: Duration::from_millis(100),
    answer: Duration::from_secs(10),
};
/// Where the second scene of the book starts.
const SECOND: u32 = 5_000;

/// These devices play only videos.
struct NoOutput;

impl Output for NoOutput {
    fn open(&mut self, _: Lost) -> Result<Box<dyn Device>, OutputError> {
        Err(OutputError("This test has no output.".to_owned()))
    }
}

/// What one device told its browser, and when.
type Orders = Arc<Mutex<Vec<(Instant, Order)>>>;

/// The app of one device, while it runs.
struct App {
    stage: Stage,
    session: Session,
    devices: Devices,
    orders: Orders,
    tabs: Arc<AtomicUsize>,
    work: Vec<tokio::task::JoinHandle<()>>,
    _events: mpsc::UnboundedReceiver<Event>,
}

struct Home {
    root: PathBuf,
    name: String,
    library: Library,
    port: u16,
}

impl Drop for Home {
    fn drop(&mut self) {
        // Windows can hold a file for a moment. The system cleans its temporary folder anyway.
        std::fs::remove_dir_all(&self.root).ok();
    }
}

fn track(number: u32) -> TrackId {
    format!("video{number:07}").try_into().unwrap()
}

fn catalog() -> Vec<(Style, readsonance_music::catalog::CatalogTrack)> {
    let line = |number: u32| {
        let id = track(number).to_string();
        let video = format!("AAAAAAAAAA{number}");
        format!(
            r#"{{"id":"{id}","title":"{id}","artist":"Somebody","links":[{{"youtube":"{video}"}}],"claims":{{"assistant":{{"tags":{{"mood":0.7,"energy":0.1}},"vocals":"none"}}}}}}"#
        )
    };
    (1..=3)
        .map(|number| (Style::Game, read_catalog(&line(number)).unwrap().remove(0)))
        .collect()
}

impl Home {
    async fn new(name: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "readsonance-play-{}-{number}-{name}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let library = Library::open(&root.join("library"), Limits::default(), SystemTime)
            .await
            .unwrap();
        // A free port that stays the same after the app starts again.
        let port = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = port.local_addr().unwrap().port();
        Self {
            root,
            name: name.to_owned(),
            library,
            port,
        }
    }

    fn key(&self) -> PathBuf {
        Path::new(&self.root).join("key")
    }

    async fn start(&self) -> App {
        let options = Options {
            port: self.port,
            network: Network::Loopback,
            calm: Duration::from_millis(100),
        };
        let (devices, events, calls) =
            Devices::start(self.library.clone(), &self.key(), &self.name, options)
                .await
                .unwrap();
        let (tell, mut orders_of_session) = mpsc::unbounded_channel();
        let (session, task) =
            Session::start(self.library.clone(), catalog(), NoOutput, move |order| {
                // The app can end first.
                let _ = tell.send(order);
            })
            .await
            .unwrap();
        let orders = Orders::default();
        let (log, reports) = (orders.clone(), session.reports());
        reports.send(Input::Available(SourceKind::Youtube, true));
        let browser = async move {
            while let Some(order) = orders_of_session.recv().await {
                if let Order::Play(start) = &order {
                    reports.send(Input::Heard(start.play, Signal::Sounding));
                }
                log.lock().unwrap().push((Instant::now(), order));
            }
        };
        let tabs = Arc::new(AtomicUsize::new(0));
        let opened = tabs.clone();
        let (stage, owner) = Stage::start(
            session.clone(),
            self.library.clone(),
            devices.clone(),
            calls,
            move || {
                opened.fetch_add(1, Ordering::Relaxed);
            },
            TIMES,
        );
        App {
            stage,
            session,
            devices,
            orders,
            tabs,
            work: vec![
                tokio::spawn(task),
                tokio::spawn(browser),
                tokio::spawn(owner),
            ],
            _events: events,
        }
    }

    /// Makes another device call this address from now on. It must not run.
    async fn calls_through(&self, other: &DeviceId, address: SocketAddr) {
        let address = address.to_string();
        self.library
            .found_peer(other, "PC", Some(&address))
            .await
            .unwrap();
    }

    async fn lock(&self, number: u32) {
        let lock = BookChoice::Lock(Some(track(number)));
        self.library.choose_for_book(&book(), &lock).await.unwrap();
    }
}

impl App {
    /// Ends as an app that somebody kills: nobody says goodbye.
    async fn kill(self) {
        for work in &self.work {
            work.abort();
        }
        for work in self.work {
            // It ended because of the abort.
            let _ = work.await;
        }
    }

    async fn pair_with(&self, other: &Self) {
        other.devices.invite();
        let mut view = other.devices.view();
        let shown = view.wait_for(|view| view.invitation.is_some());
        let shown = timeout(PATIENCE, shown).await.unwrap().unwrap().clone();
        self.devices
            .pair(&shown.invitation.unwrap().code.link, None);
        for (app, count) in [(self, 1), (other, 1)] {
            let mut view = app.devices.view();
            let is_paired = view.wait_for(|view| {
                view.devices.len() >= count && view.devices.iter().all(|one| one.synced.is_some())
            });
            timeout(PATIENCE, is_paired).await.unwrap().unwrap();
        }
    }

    /// Opens a book with two scenes on the last page of the first one.
    async fn reads(&self) {
        let scene = |start, end| Scene {
            start: at(start),
            end: at(end),
            words: 900,
            tags: serde_json::from_str(r#"{"mood":0.7,"energy":0.1}"#).unwrap(),
            peak: None,
        };
        self.stage.read(Read::Opened {
            book: book(),
            sections: vec![2 * SECOND],
        });
        self.stage.read(Read::Cues {
            book: book(),
            sheet: CueSheet {
                method: 1,
                scenes: vec![scene(0, SECOND), scene(SECOND, 2 * SECOND)],
            },
            complete: true,
        });
        self.turns_to(SECOND - 500);
        self.stage.settle().await;
    }

    fn turns_to(&self, offset: u32) {
        self.stage.read(Read::Shown {
            book: book(),
            start: at(offset),
            end: at(offset + 500),
        });
    }

    async fn sees(&self, what: impl FnMut(&StageView) -> bool) -> StageView {
        let mut view = self.stage.view();
        let view = timeout(PATIENCE, view.wait_for(what)).await;
        view.unwrap().unwrap().clone()
    }

    async fn plays_there(&self) -> StageView {
        self.sees(|view| {
            let is_there = matches!(
                view.place,
                Place::There {
                    is_connected: true,
                    ..
                }
            );
            is_there && matches!(view.player.status, Status::Playing(_))
        })
        .await
    }

    async fn sees_why(&self, why: Why) {
        self.sees(|view| match &view.place {
            Place::Here {
                notice: Some(notice),
            } => notice.why == why,
            _ => false,
        })
        .await;
    }

    /// The tracks that this device started.
    fn plays(&self) -> Vec<PlayId> {
        let orders = self.orders.lock().unwrap();
        let plays = orders.iter().filter_map(|(_, order)| match order {
            Order::Play(start) => Some(start.play),
            _ => None,
        });
        plays.collect()
    }

    /// Whether this device makes a sound, after all its orders.
    fn sounds(&self) -> bool {
        let orders = self.orders.lock().unwrap();
        let last = orders
            .iter()
            .rev()
            .find(|(_, order)| matches!(order, Order::Play(_) | Order::Stop(_)));
        matches!(last, Some((_, Order::Play(_))))
    }

    async fn until(&self, what: impl Fn(&Self) -> bool) {
        let wait = async {
            while !what(self) {
                sleep(Duration::from_millis(5)).await;
            }
        };
        timeout(PATIENCE, wait).await.unwrap();
    }
}

fn book() -> BookId {
    "a".repeat(64).try_into().unwrap()
}

fn at(offset: u32) -> Locator {
    Locator {
        section: 0,
        offset,
        context: 0,
    }
}

/// A cable between two devices. The test can pull it out.
struct Cable {
    address: SocketAddr,
    is_in: watch::Sender<bool>,
}

impl Cable {
    async fn to(port: u16) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (is_in, state) = watch::channel(true);
        tokio::spawn(async move {
            while let Ok((mut near, _)) = listener.accept().await {
                let mut state = state.clone();
                tokio::spawn(async move {
                    if !*state.borrow_and_update() {
                        return;
                    }
                    // The other device can be away.
                    let Ok(mut far) = TcpStream::connect(("127.0.0.1", port)).await else {
                        return;
                    };
                    tokio::select! {
                        _ = tokio::io::copy_bidirectional(&mut near, &mut far) => {}
                        _ = state.wait_for(|is_in| !is_in) => {}
                    }
                });
            }
        });
        Self { address, is_in }
    }
}

/// A phone that reads and a computer, with one track for the whole book. The phone calls the
/// computer over a cable.
async fn phone_and_computer() -> (Home, App, Home, App, Cable) {
    let (phone_home, computer_home) = (Home::new("Phone").await, Home::new("PC").await);
    phone_home.lock(1).await;
    let (phone, computer) = (phone_home.start().await, computer_home.start().await);
    phone.pair_with(&computer).await;
    let choices = async {
        while computer_home
            .library
            .book_choices(&book())
            .await
            .unwrap()
            .lock
            .is_none()
        {
            sleep(Duration::from_millis(10)).await;
        }
    };
    timeout(PATIENCE, choices).await.unwrap();
    phone.kill().await;
    let cable = Cable::to(computer_home.port).await;
    phone_home
        .calls_through(computer_home.library.device(), cable.address)
        .await;
    let phone = phone_home.start().await;
    phone.reads().await;
    (phone_home, phone, computer_home, computer, cable)
}

/// The plan does not tell about scenes that the reader did not reach.
async fn knows_the_second_scene(app: &App) -> bool {
    let scenes = app.session.scenes(&book()).await.unwrap();
    scenes.details(at(SECOND)).is_some()
}

async fn learns_the_second_scene(app: &App) {
    let learns = async {
        while !knows_the_second_scene(app).await {
            sleep(Duration::from_millis(5)).await;
        }
    };
    timeout(PATIENCE, learns).await.unwrap();
}

#[tokio::test]
async fn a_page_reaches_the_music_of_the_other_device_at_once() {
    let (_phone_home, phone, computer_home, computer, _cable) = phone_and_computer().await;
    phone.stage.press(Press::Music(true));
    phone.until(App::sounds).await;
    phone
        .stage
        .play_on(computer_home.library.device().clone(), false)
        .unwrap();
    let view = phone.plays_there().await;
    assert_eq!(view.player.track.unwrap().title, "video0000001");
    phone.until(|phone| !phone.sounds()).await;
    assert_eq!(phone.plays().len(), 1);
    assert_eq!(computer.plays().len(), 1);
    let is_serving = |view: &StageView| matches!(view.place, Place::Serving { .. });
    computer.sees(is_serving).await;
    assert!(computer.stage.scenes(&book()).await.is_none());

    // Both count a page after the same time on the screen, so the difference is the way.
    assert!(!knows_the_second_scene(&computer).await);
    phone.turns_to(SECOND);
    let here = async {
        learns_the_second_scene(&phone).await;
        Instant::now()
    };
    let there = async {
        learns_the_second_scene(&computer).await;
        Instant::now()
    };
    let (here, there) = tokio::join!(here, there);
    let late = there.saturating_duration_since(here);
    assert!(late < Duration::from_secs(1), "{late:?}");

    // The buttons work there, and only there.
    phone.stage.press(Press::Pause);
    phone
        .sees(|view| matches!(view.player.status, Status::Paused(_)))
        .await;
    phone.stage.press(Press::Youtube);
    computer
        .until(|computer| computer.tabs.load(Ordering::Relaxed) == 1)
        .await;
    assert_eq!(phone.tabs.load(Ordering::Relaxed), 0);
    assert_eq!(phone.plays().len(), 1);
}

#[tokio::test]
async fn the_music_goes_on_when_the_connection_breaks_for_a_moment() {
    let (_phone_home, phone, computer_home, computer, cable) = phone_and_computer().await;
    phone.stage.press(Press::Music(true));
    phone
        .stage
        .play_on(computer_home.library.device().clone(), false)
        .unwrap();
    phone.plays_there().await;
    cable.is_in.send_replace(false);
    let is_away = |view: &StageView| {
        matches!(
            view.place,
            Place::There {
                is_connected: false,
                ..
            }
        )
    };
    phone.sees(is_away).await;
    phone.turns_to(SECOND);
    cable.is_in.send_replace(true);
    phone.plays_there().await;
    learns_the_second_scene(&computer).await;
    assert_eq!(computer.plays().len(), 1);
    assert!(computer.sounds());
    assert!(!phone.sounds());
}

#[tokio::test]
async fn a_lost_connection_lets_the_track_end_and_starts_nothing() {
    let (_phone_home, phone, computer_home, computer, cable) = phone_and_computer().await;
    phone
        .stage
        .play_on(computer_home.library.device().clone(), false)
        .unwrap();
    phone.stage.press(Press::Music(true));
    phone
        .sees(|view| matches!(view.place, Place::There { .. }))
        .await;
    phone.stage.press(Press::Music(true));
    phone.plays_there().await;
    let before = phone.plays();
    cable.is_in.send_replace(false);
    phone.sees_why(Why::Lost).await;
    assert_eq!(phone.plays(), before);
    assert!(!phone.sounds());

    // The computer goes on until the end of the track.
    sleep(TIMES.lost).await;
    assert!(computer.sounds());
    let play = computer.plays()[0];
    computer.session.send(Input::Heard(play, Signal::Ended));
    computer
        .sees(|view| matches!(view.place, Place::Here { .. }))
        .await;
    assert_eq!(computer.plays().len(), 1);

    // Only the person starts the music here.
    phone.stage.play_here();
    phone.until(App::sounds).await;
}

#[tokio::test]
async fn an_app_that_ends_loses_the_music() {
    let (phone_home, phone, computer_home, computer, _cable) = phone_and_computer().await;
    phone.stage.press(Press::Music(true));
    let device = computer_home.library.device().clone();
    phone.stage.play_on(device.clone(), false).unwrap();
    phone.plays_there().await;

    // The phone starts again and gets its computer back without a question.
    phone.kill().await;
    let phone = phone_home.start().await;
    phone.reads().await;
    phone.stage.play_on(device.clone(), false).unwrap();
    phone
        .sees(|view| matches!(view.place, Place::There { .. }))
        .await;
    phone.stage.press(Press::Music(true));
    phone.plays_there().await;
    assert_eq!(phone.plays().len(), 0);

    // The app of the computer ends for good.
    computer.kill().await;
    phone.sees_why(Why::Lost).await;
    assert_eq!(phone.plays().len(), 0);
    let computer = computer_home.start().await;
    sleep(TIMES.lost).await;
    assert_eq!(computer.plays().len(), 0);

    // Trying it again brings back the music that played, without another press.
    phone.stage.play_on(device, false).unwrap();
    phone.plays_there().await;
    assert!(computer.sounds());
    assert_eq!(phone.plays().len(), 0);
}

#[tokio::test]
async fn a_second_reader_asks_before_it_takes_the_computer() {
    let (_phone_home, phone, computer_home, computer, _cable) = phone_and_computer().await;
    let device = computer_home.library.device().clone();
    let tablet_home = Home::new("Tablet").await;
    let tablet = tablet_home.start().await;
    tablet.pair_with(&computer).await;
    tablet.reads().await;
    phone.stage.press(Press::Music(true));
    phone.stage.play_on(device.clone(), false).unwrap();
    phone.plays_there().await;

    tablet.stage.play_on(device.clone(), false).unwrap();
    tablet.sees_why(Why::Busy).await;
    assert!(computer.sounds());
    phone.plays_there().await;

    tablet.stage.press(Press::Music(true));
    tablet.stage.play_on(device, true).unwrap();
    tablet.plays_there().await;
    phone.sees_why(Why::Taken).await;
    // The phone does not take it back.
    sleep(TIMES.lost).await;
    tablet.plays_there().await;
    phone.sees_why(Why::Taken).await;
    assert!(!phone.sounds());
}

#[tokio::test]
async fn a_choice_on_the_phone_changes_the_music_of_the_computer() {
    let (phone_home, phone, computer_home, computer, _cable) = phone_and_computer().await;
    phone.stage.press(Press::Music(true));
    let device = computer_home.library.device().clone();
    phone.stage.play_on(device, false).unwrap();
    phone.plays_there().await;
    phone_home.lock(2).await;
    phone.stage.choose(book()).await;
    phone
        .sees(|view| {
            let track = view.player.track.as_ref();
            track.is_some_and(|track| track.title == "video0000002")
        })
        .await;
    assert_eq!(computer.plays().len(), 2);
    assert_eq!(phone.plays().len(), 0);
}

#[tokio::test]
async fn the_music_comes_back_to_the_phone() {
    let (_phone_home, phone, computer_home, computer, _cable) = phone_and_computer().await;
    phone.stage.press(Press::Music(true));
    let device = computer_home.library.device().clone();
    phone.stage.play_on(device, false).unwrap();
    phone.plays_there().await;
    phone.stage.play_here();
    phone.until(App::sounds).await;
    computer.until(|computer| !computer.sounds()).await;
    phone
        .sees(|view| view.place == Place::Here { notice: None })
        .await;
    computer
        .sees(|view| view.place == Place::Here { notice: None })
        .await;
    assert_eq!(computer.plays().len(), 1);
}
