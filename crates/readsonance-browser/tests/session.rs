//! The session between the app and an extension, through the real native host.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test stops at the first surprise"
)]

mod common;

use std::process::Stdio;
use std::time::Duration;

use common::{Folder, HOST};
use readsonance_browser::{
    Addition, Browser, EXTENSION_ORIGIN, FrameError, LARGEST_FRAME, Mark, Order, PROTOCOL, Report,
    Signal, Status, Video, connect, read_frame, write_frame,
};
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::mpsc;
use tokio::time::timeout;

const LIMIT: Duration = Duration::from_secs(20);

/// The app, without its player.
struct App {
    folder: Folder,
    browser: Browser,
    reports: mpsc::UnboundedReceiver<Report>,
    additions: mpsc::UnboundedReceiver<Addition>,
}

impl App {
    fn start() -> Self {
        let folder = Folder::new();
        let (sender, reports) = mpsc::unbounded_channel();
        let (adder, additions) = mpsc::unbounded_channel();
        let browser = Browser::start(
            folder.path(),
            move |report| {
                let _ = sender.send(report);
            },
            move |addition| {
                let _ = adder.send(addition);
            },
        )
        .unwrap();
        Self {
            folder,
            browser,
            reports,
            additions,
        }
    }

    /// Adds a video with an extension that has no session.
    async fn add(&mut self, protocol: u32) -> Extension {
        let mut extension = Extension::start(&self.folder);
        extension
            .say(json!({
                "type": "add",
                "protocol": protocol,
                "video": "AAAAAAAAAAA",
                "title": "The sea"
            }))
            .await;
        extension
    }

    async fn addition(&mut self) -> Addition {
        timeout(LIMIT, self.additions.recv())
            .await
            .unwrap()
            .unwrap()
    }

    async fn report(&mut self) -> Report {
        timeout(LIMIT, self.reports.recv()).await.unwrap().unwrap()
    }

    /// An extension that already has its session.
    async fn connected(&mut self) -> Extension {
        let mark = self.browser.begin().unwrap();
        let mut extension = Extension::start(&self.folder);
        extension.hello(&mark).await;
        assert_eq!(extension.read().await, Some(json!({"type": "welcome"})));
        assert_eq!(self.report().await, Report::Connected);
        extension
    }
}

/// The browser with the extension, which starts the real host.
struct Extension {
    host: Child,
    input: Option<ChildStdin>,
    output: ChildStdout,
}

impl Extension {
    fn start(folder: &Folder) -> Self {
        Self::start_as(folder, EXTENSION_ORIGIN)
    }

    fn start_as(folder: &Folder, origin: &str) -> Self {
        let place = folder.path().join("host").join("version");
        std::fs::create_dir_all(&place).unwrap();
        let program = place.join(std::path::Path::new(HOST).file_name().unwrap());
        if !program.exists() {
            // A copy that another thread still writes cannot start, and a link always can.
            std::fs::hard_link(HOST, &program)
                .or_else(|_| std::fs::copy(HOST, &program).map(drop))
                .unwrap();
        }
        let mut host = Command::new(program)
            .arg(origin)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        Self {
            input: host.stdin.take(),
            output: host.stdout.take().unwrap(),
            host,
        }
    }

    async fn write(&mut self, bytes: &[u8]) {
        write_frame(self.input.as_mut().unwrap(), bytes)
            .await
            .unwrap();
    }

    async fn say(&mut self, message: Value) {
        self.write(message.to_string().as_bytes()).await;
    }

    async fn hello(&mut self, mark: &Mark) {
        self.say(json!({"type": "hello", "protocol": PROTOCOL, "mark": mark.as_str()}))
            .await;
    }

    async fn read(&mut self) -> Option<Value> {
        let bytes = timeout(LIMIT, read_frame(&mut self.output))
            .await
            .unwrap()
            .unwrap();
        bytes.map(|bytes| serde_json::from_slice(&bytes).unwrap())
    }

    async fn has_ended(&mut self) {
        timeout(LIMIT, self.host.wait()).await.unwrap().unwrap();
    }
}

fn play(play: u64) -> Order {
    Order::Play {
        play,
        video: Video::new("AAAAAAAAAAA").unwrap(),
        from: 0.0,
    }
}

#[tokio::test]
async fn orders_and_signals_pass_at_the_same_time() {
    const MESSAGES: u64 = 2000;
    let mut app = App::start();
    let mut extension = app.connected().await;
    let browser = app.browser.clone();
    let mut input = extension.input.take().unwrap();

    let signals = async {
        for play in 0..MESSAGES {
            let message = json!({"type": "signal", "play": play, "signal": "sounding"});
            write_frame(&mut input, message.to_string().as_bytes())
                .await
                .unwrap();
        }
    };
    let reports = async {
        for number in 0..MESSAGES {
            let expected = Report::Signal {
                play: number,
                signal: Signal::Sounding,
            };
            assert_eq!(app.report().await, expected);
            // Each signal gets an order, so both directions are always full.
            browser.order(play(number));
        }
    };
    let orders = async {
        for number in 0..MESSAGES {
            assert_eq!(extension.read().await.unwrap()["play"], number);
        }
    };
    tokio::join!(signals, reports, orders);
}

#[tokio::test]
async fn a_stranger_does_not_disturb_the_session() {
    let mut app = App::start();
    let mut extension = app.connected().await;

    let mut other = Extension::start(&app.folder);
    other.hello(&Mark::new().unwrap()).await;
    let refused = json!({"type": "refused", "reason": "mark"});
    assert_eq!(other.read().await, Some(refused));

    app.browser.order(play(1));
    assert_eq!(extension.read().await.unwrap()["type"], "play");
    assert_eq!(*app.browser.status().borrow(), Status::Connected);
    assert!(app.reports.try_recv().is_err());
}

#[tokio::test]
async fn a_mark_is_good_for_one_session() {
    let mut app = App::start();
    let old = app.browser.begin().unwrap();
    let new = app.browser.begin().unwrap();
    let mut extension = Extension::start(&app.folder);
    extension.hello(&old).await;
    assert_eq!(extension.read().await.unwrap()["type"], "refused");

    let mut extension = Extension::start(&app.folder);
    extension.hello(&new).await;
    assert_eq!(extension.read().await.unwrap()["type"], "welcome");
    assert_eq!(app.report().await, Report::Connected);
    let mut again = Extension::start(&app.folder);
    again.hello(&new).await;
    assert_eq!(again.read().await.unwrap()["type"], "refused");
}

#[tokio::test]
async fn an_extension_of_another_version_is_named() {
    let mut app = App::start();
    let mark = app.browser.begin().unwrap();
    let mut extension = Extension::start(&app.folder);
    extension
        .say(json!({"type": "hello", "protocol": PROTOCOL + 1, "mark": mark.as_str()}))
        .await;
    let refused = json!({"type": "refused", "reason": "version"});
    assert_eq!(extension.read().await, Some(refused));
    let mut status = app.browser.status();
    timeout(LIMIT, status.wait_for(|status| *status == Status::Outdated))
        .await
        .unwrap()
        .unwrap();
    assert!(app.reports.try_recv().is_err());
}

#[tokio::test]
async fn the_session_ends_when_the_person_takes_the_tab() {
    let mut app = App::start();
    let mut extension = app.connected().await;
    extension
        .say(json!({"type": "signal", "play": 4, "signal": "taken"}))
        .await;
    let taken = Report::Signal {
        play: 4,
        signal: Signal::Taken,
    };
    assert_eq!(app.report().await, taken);
    assert_eq!(app.report().await, Report::Over);
    assert_eq!(extension.read().await, None);
    extension.has_ended().await;
}

#[tokio::test]
async fn a_message_that_nobody_knows_ends_the_session() {
    for bytes in [
        &b"{"[..],
        br#"{"type":"open","url":"https://example.org"}"#,
        br#"{"type":"signal","play":1,"signal":"other"}"#,
        br#"{"type":"hello","protocol":1,"mark":"again"}"#,
        &[0xff; 100],
    ] {
        let mut app = App::start();
        let mut extension = app.connected().await;
        extension.write(bytes).await;
        assert_eq!(app.report().await, Report::Over);
        assert_eq!(extension.read().await, None);
    }
}

#[tokio::test]
async fn a_message_that_is_too_large_ends_the_session() {
    let mut app = App::start();
    let mut extension = app.connected().await;
    let length = u32::try_from(LARGEST_FRAME + 1).unwrap();
    let input = extension.input.as_mut().unwrap();
    input.write_all(&length.to_ne_bytes()).await.unwrap();
    assert_eq!(app.report().await, Report::Over);
    extension.has_ended().await;
}

#[tokio::test]
async fn each_side_learns_that_the_other_one_is_gone() {
    // The browser closes.
    let mut app = App::start();
    let mut extension = app.connected().await;
    drop(extension.input.take());
    assert_eq!(app.report().await, Report::Over);
    extension.has_ended().await;

    // The host is killed.
    let mut extension = app.connected().await;
    extension.host.kill().await.unwrap();
    assert_eq!(app.report().await, Report::Over);

    // The app closes.
    let mut extension = app.connected().await;
    let App {
        folder: _folder,
        browser,
        ..
    } = app;
    drop(browser);
    assert_eq!(extension.read().await, None);
    extension.has_ended().await;
}

#[tokio::test]
async fn a_new_session_ends_the_old_one() {
    let mut app = App::start();
    let mut old = app.connected().await;
    let mark = app.browser.begin().unwrap();
    assert_eq!(app.report().await, Report::Over);
    assert_eq!(old.read().await, None);
    let mut new = Extension::start(&app.folder);
    new.hello(&mark).await;
    assert_eq!(app.report().await, Report::Connected);
}

#[tokio::test]
async fn a_program_without_the_key_learns_nothing() {
    let app = App::start();
    let path = app.folder.path().join("link.json");
    let mut place: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    for key in ["", "0", &"0".repeat(32), &"0".repeat(LARGEST_FRAME / 2)] {
        place["key"] = json!(key);
        std::fs::write(&path, place.to_string()).unwrap();
        let mut stream = connect(app.folder.path()).await.unwrap();
        let answer = timeout(LIMIT, read_frame(&mut stream)).await.unwrap();
        // A socket can say that the other side did not read everything.
        assert!(
            matches!(answer, Ok(None) | Err(FrameError::Io(_))),
            "{answer:?}"
        );
    }
}

#[tokio::test]
async fn the_host_works_only_for_our_extension_and_a_running_app() {
    let app = App::start();
    let origin = "chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/";
    let mut other = Extension::start_as(&app.folder, origin);
    assert_eq!(other.read().await, None);
    let status = other.host.wait().await.unwrap();
    assert!(!status.success());

    let App {
        folder, browser, ..
    } = app;
    drop(browser);
    let mut extension = Extension::start(&folder);
    assert_eq!(extension.read().await, None);
    extension.has_ended().await;

    for text in ["", "{}", "[1]", r#"{"address":1,"key":2}"#] {
        std::fs::write(folder.path().join("link.json"), text).unwrap();
        let mut extension = Extension::start(&folder);
        assert_eq!(extension.read().await, None);
        extension.has_ended().await;
    }
}

#[tokio::test(start_paused = true)]
async fn says_when_the_extension_does_not_answer() {
    let app = App::start();
    let mut status = app.browser.status();
    assert_eq!(*status.borrow_and_update(), Status::Idle);
    let start = tokio::time::Instant::now();
    app.browser.begin().unwrap();
    status.changed().await.unwrap();
    assert_eq!(*status.borrow_and_update(), Status::Waiting);
    status.changed().await.unwrap();
    assert_eq!(*status.borrow_and_update(), Status::Silent);
    assert_eq!(start.elapsed().as_secs(), 10);
    app.browser.end();
    status.changed().await.unwrap();
    assert_eq!(*status.borrow_and_update(), Status::Idle);
}

#[cfg(unix)]
#[tokio::test]
async fn other_users_cannot_open_the_link() {
    use std::os::unix::fs::PermissionsExt as _;

    let app = App::start();
    let mode = |path: &std::path::Path| {
        let metadata = std::fs::metadata(path).unwrap();
        metadata.permissions().mode() & 0o777
    };
    assert_eq!(mode(app.folder.path()), 0o700);
    assert_eq!(mode(&app.folder.path().join("link.json")), 0o600);
    assert_eq!(mode(&app.folder.path().join("link.sock")), 0o600);
}

#[tokio::test]
async fn a_video_is_added_without_a_session() {
    let mut app = App::start();
    for (is_new, answer) in [(true, "added"), (false, "known")] {
        let mut extension = app.add(PROTOCOL).await;
        let addition = app.addition().await;
        assert_eq!(addition.video, Video::new("AAAAAAAAAAA").unwrap());
        assert_eq!(addition.title, "The sea");
        addition.stored(is_new);
        assert_eq!(extension.read().await, Some(json!({ "type": answer })));
    }
    // The app could not store it.
    let mut extension = app.add(PROTOCOL).await;
    drop(app.addition().await);
    let answer = json!({"type": "refused", "reason": "failed"});
    assert_eq!(extension.read().await, Some(answer));

    let mut extension = app.add(PROTOCOL - 1).await;
    let answer = json!({"type": "refused", "reason": "version"});
    assert_eq!(extension.read().await, Some(answer));
    assert!(app.additions.try_recv().is_err());
    assert_eq!(*app.browser.status().borrow(), Status::Idle);
    assert!(app.reports.try_recv().is_err());
}

#[tokio::test]
async fn a_new_video_does_not_disturb_the_session() {
    let mut app = App::start();
    let mut session = app.connected().await;
    let mut extension = app.add(PROTOCOL).await;
    app.addition().await.stored(true);
    assert_eq!(extension.read().await, Some(json!({"type": "added"})));
    drop(extension);
    app.browser.order(Order::Pause { play: 4 });
    let pause = json!({"type": "pause", "play": 4});
    assert_eq!(session.read().await, Some(pause));
    assert_eq!(*app.browser.status().borrow(), Status::Connected);
    assert!(app.reports.try_recv().is_err());
    assert!(app.additions.try_recv().is_err());
}
