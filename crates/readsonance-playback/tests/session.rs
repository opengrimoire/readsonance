//! The whole way of a local file: from a folder, through the library and the director, to an output
//! that the test reads by hand.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test stops at the first surprise"
)]

use std::collections::BTreeMap;
use std::fs::{copy, create_dir_all, remove_dir_all, remove_file};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use readsonance_book::{Limits, Locator};
use readsonance_director::{Signal, Source, SourceKind, Status};
use readsonance_library::{BookChoices, BookId, Library, SystemTime};
use readsonance_music::catalog::{CatalogTrack, TrackId, read_catalog};
use readsonance_music::vocabulary::Style;
use readsonance_playback::{Device, Input, Lost, Order, Output, OutputError, Session, Tap, View};
use readsonance_scenes::{Character, CueSheet, Mention, Role, Scene, Spelling};
use tokio::sync::mpsc::unbounded_channel;
use tokio::time::{sleep, timeout};

/// Long enough for a very busy computer.
const DEADLINE: Duration = Duration::from_secs(60);
const RATE: u32 = 48_000;
const SOUND: &str = "flac.flac";

/// A device that nobody hears.
struct QuietOutput;

#[derive(Default)]
struct QuietDevice {
    is_over: Arc<AtomicBool>,
}

impl Output for QuietOutput {
    fn open(&mut self, _: Lost) -> Result<Box<dyn Device>, OutputError> {
        Ok(Box::<QuietDevice>::default())
    }
}

impl Device for QuietDevice {
    fn rate(&self) -> u32 {
        RATE
    }

    fn channels(&self) -> usize {
        2
    }

    fn play(&mut self, mut tap: Tap) {
        let is_over = Arc::clone(&self.is_over);
        std::thread::spawn(move || {
            while !is_over.load(Ordering::Relaxed) {
                // 10 ms of two channels.
                tap.by_ref().take(960).for_each(drop);
                std::thread::sleep(Duration::from_millis(10));
            }
        });
    }
}

impl Drop for QuietDevice {
    fn drop(&mut self) {
        self.is_over.store(true, Ordering::Relaxed);
    }
}

struct Home {
    root: PathBuf,
    library: Library,
    track: TrackId,
}

impl Home {
    /// A library with one short file, which plays only when the person locks it.
    async fn new(name: &str) -> Self {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("session-{name}"));
        let _ = remove_dir_all(&root);
        create_dir_all(root.join("music")).unwrap();
        let sounds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/sounds");
        copy(sounds.join(SOUND), root.join("music").join(SOUND)).unwrap();
        let library = Library::open(&root.join("library"), Limits::default(), SystemTime)
            .await
            .unwrap();
        library.add_music_folder(&root.join("music")).await.unwrap();
        library.scan_music(|_| {}).await.unwrap();
        let track = library.local_tracks().await.unwrap().remove(0).id;
        Self {
            root,
            library,
            track,
        }
    }

    /// Starts a session and reads the first page of a book, with one track in every scene.
    async fn read(&self) -> Session {
        self.read_with(Vec::new(), self.track.clone(), |_| {}).await
    }

    async fn read_with(
        &self,
        catalog: Vec<(Style, CatalogTrack)>,
        track: TrackId,
        youtube: impl FnMut(Order) + Send + 'static,
    ) -> Session {
        let (session, task) = Session::start(self.library.clone(), catalog, QuietOutput, youtube)
            .await
            .unwrap();
        tokio::spawn(task);
        let book: BookId = "a".repeat(64).try_into().unwrap();
        session.send(Input::Opened {
            book: book.clone(),
            sections: vec![10_000],
            choices: BookChoices {
                lock: Some(track),
                ..BookChoices::default()
            },
        });
        session.send(Input::Shown {
            book,
            start: place(0),
            end: place(1000),
        });
        session.send(Input::Music(true));
        session
    }
}

fn place(offset: u32) -> Locator {
    Locator {
        section: 0,
        offset,
        context: 0,
    }
}

async fn until(session: &Session, is_so: impl FnMut(&View) -> bool) -> View {
    let mut views = session.view();
    timeout(DEADLINE, views.wait_for(is_so))
        .await
        .unwrap()
        .unwrap()
        .clone()
}

#[tokio::test]
async fn a_file_of_the_person_plays_and_the_choices_stay() {
    let home = Home::new("plays").await;
    let session = home.read().await;
    let view = until(&session, |view| matches!(view.status, Status::Playing(_))).await;
    assert!(view.track.is_some());
    let mut volume = 0.7;
    assert!((view.volume - volume).abs() < f32::EPSILON);
    volume = 0.3;
    session.send(Input::Volume(volume));
    session.send(Input::Wanted([SourceKind::Files].into()));
    until(&session, |view| view.wanted.len() == 1).await;
    // The choice is stored a moment after the last change.
    let stored = timeout(DEADLINE, async {
        while home
            .library
            .preference::<serde_json::Value>("player")
            .await
            .unwrap()
            .is_none()
        {
            sleep(Duration::from_millis(20)).await;
        }
    });
    stored.await.unwrap();
    drop(session);

    let session = home.read().await;
    let view = session.view().borrow().clone();
    assert!((view.volume - volume).abs() < f32::EPSILON);
    assert_eq!(view.wanted, [SourceKind::Files].into());
}

#[tokio::test]
async fn a_file_that_is_gone_ends_in_a_clear_state() {
    let home = Home::new("gone").await;
    remove_file(home.root.join("music").join(SOUND)).unwrap();
    let session = home.read().await;
    let failed = timeout(DEADLINE, async {
        loop {
            let failed = home.library.failed_music().await.unwrap();
            if !failed.is_empty() {
                return failed;
            }
            sleep(Duration::from_millis(50)).await;
        }
    });
    assert_eq!(failed.await.unwrap().len(), 1);
    // One file is not enough to give up.
    let is_waiting = |view: &View| matches!(view.status, Status::Waiting { .. });
    until(&session, is_waiting).await;
}

const VIDEO: &str = r#"{"id":"video0000000","title":"Rest","artist":"Somebody","links":[{"youtube":"AAAAAAAAAAA"}],"claims":{"assistant":{"tags":{"mood":0.7,"energy":0.1},"vocals":"none"}}}"#;

fn has_video(session: &Session) -> bool {
    let pool = session.pool().borrow().clone();
    pool.tracks()
        .any(|track| track.track.sources.iter().any(is_video))
}

fn is_video(source: &Source) -> bool {
    matches!(source, Source::Youtube(_))
}

#[tokio::test]
async fn a_video_that_is_not_available_stays_away_for_some_weeks() {
    let home = Home::new("unavailable").await;
    let catalog = vec![(Style::Game, read_catalog(VIDEO).unwrap().remove(0))];
    let track = catalog[0].1.id.clone();
    let (orders, mut given) = unbounded_channel();
    let session = home
        .read_with(catalog.clone(), track.clone(), move |order| {
            let _ = orders.send(order);
        })
        .await;
    let reports = session.reports();
    reports.send(Input::Available(SourceKind::Youtube, true));
    let play = timeout(DEADLINE, async {
        loop {
            if let Order::Play(start) = given.recv().await.unwrap() {
                return start.play;
            }
        }
    });
    let play = play.await.unwrap();
    assert!(has_video(&session));

    // Another failure does not mean that the video is gone.
    reports.send(Input::Heard(play, Signal::Failed));
    let stored = home.library.preference("unavailable-videos").await.unwrap();
    assert_eq!(stored, None::<BTreeMap<String, u64>>);
    reports.unavailable(play);
    let mut pools = session.pool();
    let is_gone = pools.wait_for(|pool| {
        let mut tracks = pool.tracks();
        !tracks.any(|track| track.track.sources.iter().any(is_video))
    });
    timeout(DEADLINE, is_gone).await.unwrap().unwrap();
    drop(session);

    // The app remembers it, until enough time passed.
    let mut stored: BTreeMap<String, u64> = home
        .library
        .preference("unavailable-videos")
        .await
        .unwrap()
        .unwrap();
    *stored.get_mut("AAAAAAAAAAA").unwrap() -= 31 * 24 * 60 * 60;
    home.library
        .set_preference("unavailable-videos", &stored)
        .await
        .unwrap();
    let session = home.read_with(catalog, track, |_| {}).await;
    let mut pools = session.pool();
    let is_back = pools.wait_for(|pool| pool.tracks().len() > 0);
    timeout(DEADLINE, is_back).await.unwrap().unwrap();
    assert!(has_video(&session));
}

#[tokio::test]
async fn only_the_scenes_of_the_open_book_are_told() {
    let home = Home::new("scenes").await;
    let session = home.read().await;
    let id = |letter: &str| BookId::try_from(letter.repeat(64)).unwrap();
    let scenes = session.scenes(&id("a")).await.unwrap().all();
    assert!(scenes.scenes.is_empty() && !scenes.complete);
    assert!(session.scenes(&id("b")).await.is_none());
    session.send(Input::Closed);
    assert!(session.scenes(&id("a")).await.is_none());
}

#[tokio::test]
async fn a_theme_that_was_heard_is_stored_with_the_book() {
    let home = Home::new("theme").await;
    let tags = r#"{"mood":0.7,"energy":0.1,"tension":0.05,"functions":{"rest":1}}"#;
    let catalog: Vec<_> = (0..30)
        .map(|number| {
            let id = format!("{number:012}");
            let video = &id[1..];
            // Four of them are one soundtrack.
            let work = if number < 4 { 0 } else { number };
            let line = format!(
                r#"{{"id":"{id}","title":"{id}","artist":"Somebody","work":"{work}","links":[{{"youtube":"{video}"}}],"claims":{{"assistant":{{"tags":{tags},"vocals":"none"}}}}}}"#
            );
            (Style::Game, read_catalog(&line).unwrap().remove(0))
        })
        .collect();
    let (session, task) = Session::start(home.library.clone(), catalog, QuietOutput, |_| {})
        .await
        .unwrap();
    tokio::spawn(task);
    let book: BookId = "a".repeat(64).try_into().unwrap();
    session.send(Input::Available(SourceKind::Youtube, true));
    session.send(Input::Opened {
        book: book.clone(),
        sections: vec![20_000],
        choices: BookChoices::default(),
    });
    let scene = |start| Scene {
        start: place(start),
        end: place(start + 10_000),
        words: 1800,
        tags: serde_json::from_str(tags).unwrap(),
        peak: None,
    };
    session.send(Input::Cues {
        book: book.clone(),
        sheet: CueSheet {
            method: 1,
            scenes: vec![scene(0), scene(10_000)],
        },
        complete: true,
    });
    let mentions: Vec<_> = [0, 200, 300, 10_100, 10_200, 10_300]
        .map(|offset| Mention {
            section: 0,
            offset,
            role: Role::Speaks,
        })
        .into();
    session.send(Input::Characters {
        book: book.clone(),
        characters: Some(vec![Character {
            spellings: vec![Spelling {
                text: "Haydée".to_owned(),
                count: 6,
                first: mentions[0],
            }],
            place: place(0),
            mentions,
            is_joined: false,
        }]),
    });
    session.send(Input::Shown {
        book: book.clone(),
        start: place(10_400),
        end: place(11_400),
    });
    let theme = timeout(DEADLINE, async {
        loop {
            let met = session.scenes(&book).await.unwrap().characters().list;
            if let Some(character) = met.first().filter(|met| !met.tracks.is_empty()) {
                return character.tracks.clone();
            }
            sleep(Duration::from_millis(50)).await;
        }
    });
    let theme: Vec<_> = theme
        .await
        .unwrap()
        .into_iter()
        .map(|track| track.id)
        .collect();

    session.send(Input::Listen(theme[0].clone()));
    let view = until(&session, |view| matches!(view.status, Status::Playing(_))).await;
    let Status::Playing(playing) = view.status else {
        panic!("it plays");
    };
    session.send(Input::Heard(playing.play, Signal::Sounding));
    let stored = timeout(DEADLINE, async {
        loop {
            let choices = home.library.book_choices(&book).await.unwrap();
            if !choices.kept_themes.is_empty() {
                return choices;
            }
            sleep(Duration::from_millis(20)).await;
        }
    });
    let stored = stored.await.unwrap();
    assert_eq!(stored.kept_themes, [(place(0), theme)]);
    assert!(stored.themes.is_empty());
}
