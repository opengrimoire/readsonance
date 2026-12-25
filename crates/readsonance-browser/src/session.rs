use std::io;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tokio::io::{AsyncRead, AsyncWrite, split};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::{Instant, sleep, sleep_until, timeout};

use crate::frame::{FrameError, read_frame, write_frame};
use crate::link::{Link, Stream, is_ours};
use crate::mark::Mark;
use crate::message::{Answer, Order, PROTOCOL, Refusal, Signal, ToApp, ToExtension, Video};

/// How long a mark is good.
const MARK_LIFE: Duration = Duration::from_secs(120);
/// How long the extension takes at most when all is well.
const ANSWER_LIMIT: Duration = Duration::from_secs(10);
/// How long the other side may take to say who it is, or to take a message.
const PATIENCE: Duration = Duration::from_secs(5);
/// The largest number of connections that did not say who they are yet.
const STRANGERS: usize = 8;
/// The largest number of messages from the extension that wait.
const QUEUE: usize = 64;
/// The pause after the system refuses to accept a connection.
const ACCEPT_PAUSE: Duration = Duration::from_secs(1);

/// What the session does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    /// There is no session.
    Idle,
    /// The browser opens a tab.
    Waiting,
    /// The browser had enough time, and the extension did not answer. It still can.
    Silent,
    /// The extension that answered has another version.
    Outdated,
    /// The page does not look as the extension expects, so the session ended.
    Strange,
    /// The app controls a tab.
    Connected,
}

/// Something that the player must know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Report {
    /// The app controls a tab.
    Connected,
    /// Something happened to a video.
    Signal {
        /// The play.
        play: u64,
        /// What happened.
        signal: Signal,
    },
    /// The app does not control a tab any more.
    Over,
}

/// The person pressed the button that adds the video of a page.
#[derive(Debug)]
pub struct Addition {
    /// The video.
    pub video: Video,
    /// The title of the page. Anything can be in it.
    pub title: String,
    answer: oneshot::Sender<Answer>,
}

impl Addition {
    /// Tells the person whether the video is new. Without an answer, they see that it failed.
    pub fn stored(self, is_new: bool) {
        let answer = if is_new { Answer::Added } else { Answer::Known };
        // The browser can be gone already.
        let _ = self.answer.send(answer);
    }
}

type Additions = Arc<dyn Fn(Addition) + Send + Sync>;

enum Command {
    Begin(Mark),
    Order(Order),
    End,
}

/// Controls one tab of the browser at a time.
///
/// It stops when the last copy is gone, and then the extension pauses the tab.
#[derive(Clone, Debug)]
pub struct Browser {
    commands: mpsc::UnboundedSender<Command>,
    status: watch::Receiver<Status>,
}

impl Browser {
    /// Starts to listen for the extension. `folder` belongs to the link alone. An addition can
    /// come without a session, and it never changes one.
    ///
    /// # Errors
    ///
    /// The app cannot listen.
    ///
    /// # Panics
    ///
    /// It needs a Tokio runtime with input and time.
    pub fn start(
        folder: &Path,
        reports: impl FnMut(Report) + Send + 'static,
        additions: impl Fn(Addition) + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let link = Link::open(folder)?;
        let (commands, inbox) = mpsc::unbounded_channel();
        let (status, watcher) = watch::channel(Status::Idle);
        let (events, news) = mpsc::channel(QUEUE);
        let session = Session {
            state: State::Idle,
            connections: 0,
            status,
            reports: Box::new(reports),
            additions: Arc::new(additions),
            events,
        };
        tokio::spawn(session.run(link, inbox, news));
        Ok(Self {
            commands,
            status: watcher,
        })
    }

    /// Ends the session, and gives the mark of the next one. Open a tab with it.
    ///
    /// # Errors
    ///
    /// The system has no random numbers.
    pub fn begin(&self) -> io::Result<Mark> {
        let mark = Mark::new()?;
        self.send(Command::Begin(mark.clone()));
        Ok(mark)
    }

    /// Sends an order to the tab. Without a session, nothing happens.
    pub fn order(&self, order: Order) {
        self.send(Command::Order(order));
    }

    /// Ends the session.
    pub fn end(&self) {
        self.send(Command::End);
    }

    /// Follows what the session does.
    pub fn status(&self) -> watch::Receiver<Status> {
        self.status.clone()
    }

    /// The task lives as long as this value, except when the runtime stops with the app.
    fn send(&self, command: Command) {
        let _ = self.commands.send(command);
    }
}

enum State {
    Idle,
    Waiting {
        mark: Mark,
        /// The time of the next change: first of the patience, then of the mark.
        until: Instant,
        is_late: bool,
    },
    Connected {
        number: u64,
        orders: mpsc::UnboundedSender<ToExtension>,
    },
}

enum Event {
    Hello {
        stream: Stream,
        protocol: u32,
        mark: String,
    },
    Message {
        number: u64,
        message: ToApp,
    },
    Closed {
        number: u64,
    },
}

/// The only owner of the state.
struct Session {
    state: State,
    /// How many connections there were. It gives each one its number.
    connections: u64,
    status: watch::Sender<Status>,
    reports: Box<dyn FnMut(Report) + Send>,
    additions: Additions,
    events: mpsc::Sender<Event>,
}

impl Session {
    async fn run(
        mut self,
        mut link: Link,
        mut commands: mpsc::UnboundedReceiver<Command>,
        mut events: mpsc::Receiver<Event>,
    ) {
        let strangers = Arc::new(tokio::sync::Semaphore::new(STRANGERS));
        loop {
            let deadline = match &self.state {
                State::Waiting { until, .. } => Some(*until),
                State::Idle | State::Connected { .. } => None,
            };
            // A mark must be in place before the tab that shows it can answer.
            tokio::select! {
                biased;
                command = commands.recv() => match command {
                    Some(command) => self.command(command),
                    None => return,
                },
                Some(event) = events.recv() => self.event(event),
                () = wait(deadline) => self.late(),
                accepted = link.accept() => match accepted {
                    Ok(stream) => {
                        // Without a free place, the connection closes here.
                        if let Ok(place) = strangers.clone().try_acquire_owned() {
                            let greeting = greet(
                                stream,
                                link.key().clone(),
                                self.events.clone(),
                                Arc::clone(&self.additions),
                            );
                            tokio::spawn(async move {
                                greeting.await;
                                drop(place);
                            });
                        }
                    }
                    Err(_) => sleep(ACCEPT_PAUSE).await,
                },
            }
        }
    }

    fn command(&mut self, command: Command) {
        match command {
            Command::Begin(mark) => {
                self.enter(State::Waiting {
                    mark,
                    until: Instant::now() + ANSWER_LIMIT,
                    is_late: false,
                });
            }
            Command::Order(order) => {
                if let State::Connected { orders, .. } = &self.state
                    && orders.send(ToExtension::Order(order)).is_err()
                {
                    // The connection just closed.
                    self.enter(State::Idle);
                }
            }
            Command::End => self.enter(State::Idle),
        }
    }

    fn event(&mut self, event: Event) {
        match event {
            Event::Hello {
                stream,
                protocol,
                mark,
            } => self.hello(stream, protocol, &mark),
            Event::Message { number, message } if self.is_now(number) => match message {
                ToApp::Signal { play, signal } => {
                    (self.reports)(Report::Signal { play, signal });
                    if signal == Signal::Taken {
                        self.enter(State::Idle);
                    }
                }
                ToApp::Hello { .. } | ToApp::Add { .. } => self.enter(State::Idle),
                ToApp::Strange => {
                    self.enter(State::Idle);
                    self.status.send_replace(Status::Strange);
                }
            },
            Event::Closed { number } if self.is_now(number) => self.enter(State::Idle),
            Event::Message { .. } | Event::Closed { .. } => {}
        }
    }

    fn is_now(&self, number: u64) -> bool {
        matches!(&self.state, State::Connected { number: now, .. } if *now == number)
    }

    fn hello(&mut self, stream: Stream, protocol: u32, shown: &str) {
        let is_expected = matches!(&self.state, State::Waiting { mark, .. } if mark.is(shown));
        if !is_expected {
            tokio::spawn(refuse(stream, Refusal::Mark));
            return;
        }
        if protocol != PROTOCOL {
            tokio::spawn(refuse(stream, Refusal::Version));
            self.enter(State::Idle);
            self.status.send_replace(Status::Outdated);
            return;
        }
        self.connections += 1;
        let number = self.connections;
        let (orders, outbox) = mpsc::unbounded_channel();
        tokio::spawn(serve(stream, number, outbox, self.events.clone()));
        self.enter(State::Connected { number, orders });
    }

    fn late(&mut self) {
        if let State::Waiting { until, is_late, .. } = &mut self.state {
            if *is_late {
                self.enter(State::Idle);
                self.status.send_replace(Status::Silent);
            } else {
                *is_late = true;
                *until += MARK_LIFE - ANSWER_LIMIT;
                self.status.send_replace(Status::Silent);
            }
        }
    }

    /// The only place that changes the state.
    fn enter(&mut self, next: State) {
        let was_connected = matches!(self.state, State::Connected { .. });
        self.state = next;
        if was_connected {
            (self.reports)(Report::Over);
        }
        let status = match &self.state {
            State::Idle => Status::Idle,
            State::Waiting { .. } => Status::Waiting,
            State::Connected { .. } => {
                (self.reports)(Report::Connected);
                Status::Connected
            }
        };
        self.status.send_replace(status);
    }
}

async fn wait(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => sleep_until(deadline).await,
        None => std::future::pending().await,
    }
}

/// Learns who connected. A connection that does not say it in time closes.
async fn greet(mut stream: Stream, key: Mark, events: mpsc::Sender<Event>, additions: Additions) {
    if !is_ours(&mut stream, &key).await {
        return;
    }
    let Ok(Ok(Some(bytes))) = timeout(PATIENCE, read_frame(&mut stream)).await else {
        return;
    };
    match ToApp::read(&bytes) {
        Ok(ToApp::Hello { protocol, mark }) => {
            let hello = Event::Hello {
                stream,
                protocol,
                mark,
            };
            let _ = events.send(hello).await;
        }
        Ok(ToApp::Add { protocol, .. }) if protocol != PROTOCOL => {
            refuse(stream, Refusal::Version).await;
        }
        Ok(ToApp::Add { video, title, .. }) => {
            let (answer, stored) = oneshot::channel();
            additions(Addition {
                video,
                title,
                answer,
            });
            let answer = match timeout(PATIENCE, stored).await {
                Ok(Ok(answer)) => answer,
                Ok(Err(_)) | Err(_) => Answer::Refused {
                    reason: Refusal::Failed,
                },
            };
            answer_and_close(stream, answer).await;
        }
        Ok(ToApp::Signal { .. } | ToApp::Strange) | Err(_) => {}
    }
}

async fn refuse(stream: Stream, reason: Refusal) {
    answer_and_close(stream, Answer::Refused { reason }).await;
}

async fn answer_and_close(mut stream: Stream, answer: Answer) {
    if say(&mut stream, &ToExtension::Answer(answer)).await.is_ok() {
        // The other side closes when it reads the answer. A pipe that closes first loses it.
        let _ = timeout(PATIENCE, read_frame(&mut stream)).await;
    }
}

/// Passes the messages of one session until one side ends it.
async fn serve(
    stream: Stream,
    number: u64,
    orders: mpsc::UnboundedReceiver<ToExtension>,
    events: mpsc::Sender<Event>,
) {
    let (reader, writer) = split(stream);
    tokio::select! {
        () = listen(reader, number, &events) => {}
        () = speak(writer, orders) => {}
    }
    let _ = events.send(Event::Closed { number }).await;
}

async fn listen(mut reader: impl AsyncRead + Unpin, number: u64, events: &mpsc::Sender<Event>) {
    while let Ok(Some(bytes)) = read_frame(&mut reader).await {
        // A message that nobody knows comes from a damaged or false extension.
        let Ok(message) = ToApp::read(&bytes) else {
            return;
        };
        if events
            .send(Event::Message { number, message })
            .await
            .is_err()
        {
            return;
        }
    }
}

async fn speak(
    mut writer: impl AsyncWrite + Unpin,
    mut orders: mpsc::UnboundedReceiver<ToExtension>,
) {
    let mut next = Some(ToExtension::Answer(Answer::Welcome));
    while let Some(message) = next {
        if say(&mut writer, &message).await.is_err() {
            return;
        }
        next = orders.recv().await;
    }
}

async fn say(
    writer: &mut (impl AsyncWrite + Unpin),
    message: &ToExtension,
) -> Result<(), FrameError> {
    let bytes = serde_json::to_vec(message).map_err(io::Error::from)?;
    timeout(PATIENCE, write_frame(writer, &bytes))
        .await
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
}
