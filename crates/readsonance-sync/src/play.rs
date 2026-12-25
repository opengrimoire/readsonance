//! Where the music plays: on this device, or on another one of the person.
//!
//! The device that makes the sound runs the director, and there is only one director for a reading
//! session. The device that reads sends the scenes, the places of the characters, what is on the
//! screen and the buttons that the person presses. It gets back what plays and why. No text of a
//! book travels.
//!
//! [`Stage`] is the one way to the music for the rest of the app.

mod core;
mod line;
mod message;
mod reading;

use std::collections::HashMap;
use std::time::Duration;

use readsonance_library::{BookChoices, BookId, DeviceId, Library};
use readsonance_music::catalog::TrackId;
use readsonance_playback::{BookScenes, Input, Session, View};
use serde::Serialize;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinSet;
use tokio::time::{Instant, sleep_until};

use self::core::{Core, Effect, LineId};
use self::message::Message;
pub use self::message::Press;
pub use self::reading::Read;
use crate::connection::Channel;
use crate::error::SyncError;
use crate::service::{Call, Calls, Devices, Trouble};

/// The messages of other devices that wait here. A device that sends faster has to wait.
const HEARD_ROOM: usize = 16;

/// How long the two devices of a session wait for each other.
#[derive(Clone, Copy, Debug)]
pub struct Times {
    /// How often each one says that it is there.
    pub beat: Duration,
    /// Without a sign for this long, the connection is broken.
    pub silence: Duration,
    /// Without a sign for this long, the session is lost.
    pub lost: Duration,
    /// The pause between two calls after a broken connection.
    pub pause: Duration,
    /// How long the answer to a call can take.
    pub answer: Duration,
}

impl Default for Times {
    fn default() -> Self {
        Self {
            beat: Duration::from_secs(5),
            silence: Duration::from_secs(12),
            lost: Duration::from_secs(30),
            pause: Duration::from_secs(2),
            answer: Duration::from_secs(10),
        }
    }
}

/// Why the music does not play on another device, although the person wanted it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case", tag = "kind", content = "trouble")]
pub enum Why {
    /// It plays for somebody else. The person can take it anyway.
    Busy,
    /// The connection was away for too long.
    Lost,
    /// Somebody else uses that device now.
    Taken,
    /// Something failed.
    Failed(Trouble),
}

/// What the person must know about the last try to use another device.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Notice {
    /// The other device.
    pub device: DeviceId,
    /// What happened.
    pub why: Why,
}

/// Where the music plays.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case", tag = "state")]
pub enum Place {
    /// On this device, for its own book.
    Here {
        /// Why it is not on another one.
        notice: Option<Notice>,
    },
    /// On this device, until the other one answers.
    Joining {
        /// The other device.
        device: DeviceId,
    },
    /// On another device.
    There {
        /// The other device.
        device: DeviceId,
        /// Whether both can talk now.
        is_connected: bool,
    },
    /// On this device, for the book of another one.
    Serving {
        /// The device that reads.
        device: DeviceId,
        /// Whether both can talk now.
        is_connected: bool,
    },
}

/// What the person sees of the music.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StageView {
    /// What plays.
    pub player: View,
    /// Where it plays.
    pub place: Place,
}

enum Ask {
    Read(Read),
    Choose(BookId),
    Press(Press),
    Listen(TrackId),
    PlayOn {
        device: DeviceId,
        replaces: bool,
        token: u64,
    },
    PlayHere,
    Dismiss,
    Settled(oneshot::Sender<()>),
}

/// The way to the music, on any device. The work ends when the last copy is dropped.
#[derive(Clone)]
pub struct Stage {
    asks: mpsc::UnboundedSender<Ask>,
    view: watch::Receiver<StageView>,
    session: Session,
}

impl Stage {
    /// Starts to decide where the music plays. `youtube` opens the tab of a new session, and never
    /// waits. The caller runs the future until it ends.
    pub fn start(
        session: Session,
        library: Library,
        devices: Devices,
        calls: Calls,
        youtube: impl FnMut() + Send + 'static,
        times: Times,
    ) -> (Self, impl Future<Output = ()> + Send + 'static) {
        let (asks, asked) = mpsc::unbounded_channel();
        let (tell, heard) = mpsc::channel(HEARD_ROOM);
        let mut local = session.view();
        let first = local.borrow_and_update().clone();
        let core = Core::new(times, first.clone());
        let (view, seen) = watch::channel(StageView {
            player: first,
            place: core.place(),
        });
        let task = Task {
            core,
            session: session.clone(),
            library,
            devices,
            youtube,
            outboxes: HashMap::new(),
            lines: JoinSet::new(),
            opening: JoinSet::new(),
            tell,
            view,
        };
        let stage = Self {
            asks,
            view: seen,
            session,
        };
        (stage, task.run(asked, calls, heard, local))
    }

    /// What plays and where, now and after each change.
    pub fn view(&self) -> watch::Receiver<StageView> {
        self.view.clone()
    }

    /// Something happened to the reading on this device.
    pub fn read(&self, read: Read) {
        self.ask(Ask::Read(read));
    }

    /// The choices for a book changed in the library. It returns when the music knows them.
    pub async fn choose(&self, book: BookId) {
        self.ask(Ask::Choose(book));
        self.settle().await;
    }

    /// Waits until the music of this device knows all that was said before.
    pub async fn settle(&self) {
        let (answer, settled) = oneshot::channel();
        self.ask(Ask::Settled(answer));
        // No answer comes when the app ends.
        let _ = settled.await;
    }

    /// The person pressed a button of the player.
    pub fn press(&self, press: Press) {
        self.ask(Ask::Press(press));
    }

    /// The person wants to hear a track of this device now. Nothing happens while another device
    /// plays, because it can have other tracks.
    pub fn listen(&self, track: TrackId) {
        self.ask(Ask::Listen(track));
    }

    /// The person wants the music on another device. `replaces` says that they know that somebody
    /// else uses it.
    ///
    /// # Errors
    ///
    /// The system gives no random numbers.
    pub fn play_on(&self, device: DeviceId, replaces: bool) -> Result<(), SyncError> {
        let token = getrandom::u64()?;
        self.ask(Ask::PlayOn {
            device,
            replaces,
            token,
        });
        Ok(())
    }

    /// The person wants the music on this device, for the book that is open here.
    pub fn play_here(&self) {
        self.ask(Ask::PlayHere);
    }

    /// The person read why the music does not play on the other device.
    pub fn dismiss(&self) {
        self.ask(Ask::Dismiss);
    }

    /// The scenes of the open book. Nothing, when another book is open or when this device plays
    /// for another one.
    pub async fn scenes(&self, book: &BookId) -> Option<BookScenes> {
        let is_own = !matches!(self.view.borrow().place, Place::Serving { .. });
        if is_own {
            self.session.scenes(book).await
        } else {
            None
        }
    }

    fn ask(&self, ask: Ask) {
        if self.asks.send(ask).is_err() {
            eprintln!("Nobody decides any more where the music plays.");
        }
    }
}

struct Task<Youtube> {
    core: Core,
    session: Session,
    library: Library,
    devices: Devices,
    youtube: Youtube,
    /// What each connection must say.
    outboxes: HashMap<LineId, mpsc::UnboundedSender<Message>>,
    lines: JoinSet<()>,
    /// The calls that did not end yet.
    opening: JoinSet<(LineId, Result<Box<Channel>, SyncError>)>,
    tell: mpsc::Sender<(LineId, Option<Message>)>,
    view: watch::Sender<StageView>,
}

impl<Youtube: FnMut() + Send> Task<Youtube> {
    async fn run(
        mut self,
        mut asks: mpsc::UnboundedReceiver<Ask>,
        mut calls: Calls,
        mut heard: mpsc::Receiver<(LineId, Option<Message>)>,
        mut local: watch::Receiver<View>,
    ) {
        loop {
            let wake = self.core.wake();
            let mut settled = None;
            tokio::select! {
                ask = asks.recv() => match ask {
                    Some(Ask::Settled(answer)) => settled = Some(answer),
                    Some(ask) => self.follow(ask),
                    None => return,
                },
                Some(call) = calls.next() => self.take(call),
                Some((line, message)) = heard.recv() => {
                    let now = Instant::now();
                    match message {
                        Some(message) => self.core.heard(now, line, message),
                        None => {
                            self.outboxes.remove(&line);
                            self.core.broken(now, line);
                        }
                    }
                }
                Some(opened) = self.opening.join_next() => {
                    // A call never fails in another way than with a result.
                    if let Ok((line, result)) = opened {
                        self.opened(line, result);
                    }
                }
                Some(_) = self.lines.join_next() => {}
                Ok(()) = local.changed() => {
                    let view = local.borrow_and_update().clone();
                    self.core.changed(view);
                }
                () = sleep_until(wake.unwrap_or_else(Instant::now)), if wake.is_some() => {
                    self.core.tick(Instant::now());
                }
            }
            for effect in self.core.effects() {
                self.perform(effect).await;
            }
            self.publish().await;
            if let Some(answer) = settled {
                // The one who asked can be gone.
                let _ = answer.send(());
            }
        }
    }

    fn follow(&mut self, ask: Ask) {
        match ask {
            Ask::Read(read) => self.core.read(read),
            Ask::Choose(book) => self.core.choose(&book),
            Ask::Press(press) => self.core.press(press),
            Ask::Listen(track) => self.core.listen(track),
            Ask::PlayOn {
                device,
                replaces,
                token,
            } => self.core.play_on(device, replaces, token),
            Ask::PlayHere => self.core.play_here(),
            Ask::Dismiss => self.core.dismiss(),
            Ask::Settled(_) => {}
        }
    }

    fn take(&mut self, call: Call) {
        match call {
            Call::Visit(device, channel) => {
                let line = self.core.visit(Instant::now(), device);
                self.join(line, *channel);
            }
            Call::Removed(device) => self.core.removed(&device),
            Call::Changed(merged) => self.core.merged(&merged),
        }
    }

    fn opened(&mut self, line: LineId, result: Result<Box<Channel>, SyncError>) {
        let result = match result {
            Ok(channel) => {
                self.join(line, *channel);
                Ok(())
            }
            Err(error) => Err(Trouble::from(&error)),
        };
        self.core.called(Instant::now(), line, result);
    }

    fn join(&mut self, line: LineId, channel: Channel) {
        let (outbox, waiting) = mpsc::unbounded_channel();
        self.outboxes.insert(line, outbox);
        self.lines
            .spawn(line::run(line, channel, waiting, self.tell.clone()));
    }

    async fn perform(&mut self, effect: Effect) {
        match effect {
            Effect::Session(input) => self.session.send(input),
            Effect::Open { book, sections } => {
                let choices = choices(&self.library, &book).await.unwrap_or_default();
                self.session.send(Input::Opened {
                    book,
                    sections,
                    choices,
                });
            }
            Effect::Choices(book) => {
                if let Some(choices) = choices(&self.library, &book).await {
                    self.session.send(Input::Choices { book, choices });
                }
            }
            Effect::Tracks => self.session.music_changed(),
            Effect::Youtube => (self.youtube)(),
            Effect::Call {
                line,
                device,
                is_first,
            } => {
                let devices = self.devices.clone();
                self.opening
                    .spawn(async move { (line, devices.call(device, is_first).await) });
            }
            Effect::Exchange(device) => self.devices.exchange(device),
            Effect::Send(line, message) => {
                if let Some(outbox) = self.outboxes.get(&line) {
                    // A connection that just ended says so in a moment.
                    let _ = outbox.send(message);
                }
            }
            Effect::Hang(line) => {
                self.outboxes.remove(&line);
            }
        }
    }

    async fn publish(&mut self) {
        let (mut player, theme) = self.core.player();
        if let Some(place) = theme {
            player.theme = self.session.name_at(place).await;
        }
        let new = StageView {
            player,
            place: self.core.place(),
        };
        self.view.send_if_modified(|shown| {
            let is_new = *shown != new;
            *shown = new;
            is_new
        });
    }
}

/// What the person chose for a book. The music goes on without it when the library fails.
async fn choices(library: &Library, book: &BookId) -> Option<BookChoices> {
    match library.book_choices(book).await {
        Ok(choices) => Some(choices),
        Err(error) => {
            eprintln!("The choices for a book cannot be read: {error}");
            None
        }
    }
}

#[cfg(test)]
mod tests;
