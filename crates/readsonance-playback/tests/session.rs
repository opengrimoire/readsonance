//! The whole way of a local file: from a folder, through the library and the director, to an output
//! that the test reads by hand.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test stops at the first surprise"
)]

use std::fs::{copy, create_dir_all, remove_dir_all, remove_file};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use readsonance_book::{Limits, Locator};
use readsonance_director::{Choices, SourceKind, Status};
use readsonance_library::{BookId, Library, SystemTime};
use readsonance_music::catalog::TrackId;
use readsonance_playback::{Device, Input, Lost, Output, OutputError, Session, Tap, View};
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

    /// Starts a session and reads the first page of a book.
    async fn read(&self) -> Session {
        let (session, task) = Session::start(self.library.clone(), Vec::new(), QuietOutput, |_| {})
            .await
            .unwrap();
        tokio::spawn(task);
        let book: BookId = "a".repeat(64).try_into().unwrap();
        session.send(Input::Opened(book.clone(), vec![10_000]));
        session.send(Input::Choices(Choices {
            book_lock: Some(self.track.clone()),
            ..Choices::default()
        }));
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
    sleep(Duration::from_millis(200)).await;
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
