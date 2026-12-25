use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::sync::Arc;
use std::time::Duration;

use readsonance_book::Locator;
use readsonance_director::{Config, PlayId, Signal, Source, SourceKind};
use readsonance_library::{BookId, Library, LibraryError};
use readsonance_music::catalog::{CatalogTrack, TrackId, VideoId};
use readsonance_music::folder::FileProblem;
use readsonance_music::vocabulary::Style;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::{oneshot, watch};
use tokio::time::{Instant, sleep_until};

use crate::conductor::{Conductor, HeardTheme, Input, Order, Start, View};
use crate::output::Output;
use crate::player::{FilePlayer, Report, Request};
use crate::pool::Pool;
use crate::scenes::BookScenes;

/// The least time between two loads of the pool while the analysis finds more and more.
const CALM: Duration = Duration::from_secs(30);
/// The volume changes many times while a person moves it, so it is stored a moment later.
const SETTLED: Duration = Duration::from_millis(500);
/// The choices of the person about the player, on this device.
const PLAYER_CHOICE: &str = "player";
/// When the last tracks were heard, on this device.
const HEARD: &str = "heard-tracks";
/// Enough to remember some days of reading.
const MOST_HEARD: usize = 500;
/// The videos that YouTube did not play for this person, and when.
const UNAVAILABLE: &str = "unavailable-videos";
/// How long the app does not try such a video again. Some of them come back.
const UNAVAILABLE_FOR: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// What the person chose about the player.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct PlayerChoice {
    volume: f32,
    wanted: BTreeSet<SourceKind>,
}

impl Default for PlayerChoice {
    fn default() -> Self {
        Self {
            volume: 0.7,
            wanted: [SourceKind::Files, SourceKind::Youtube].into(),
        }
    }
}

enum Message {
    Input(Input),
    /// The music of the person changed. Without hurry, the next load can wait for [`CALM`].
    Refresh {
        hurry: bool,
    },
    Loaded(Result<Pool, LibraryError>),
    Broken(PlayId, FileProblem),
    /// Somebody wants to see the scenes of the open book.
    Scenes(oneshot::Sender<Option<(BookId, BookScenes)>>),
    /// Somebody wants the name of the character that the open book names in a place.
    Name(Locator, oneshot::Sender<Option<String>>),
    /// YouTube says that it does not play this video for this person.
    Unavailable(PlayId),
}

/// Plays music for the open book. It ends when the last copy is dropped.
#[derive(Clone)]
pub struct Session {
    messages: UnboundedSender<Message>,
    view: watch::Receiver<View>,
    pool: watch::Receiver<Arc<Pool>>,
}

/// Lets the player of the browser answer.
#[derive(Clone)]
pub struct Reports(tokio::sync::mpsc::WeakUnboundedSender<Message>);

impl Reports {
    /// Tells the session. Nothing happens when it is over.
    pub fn send(&self, input: Input) {
        self.tell(Message::Input(input));
    }

    /// The video of a play is not available for this person. The app does not try it again for some
    /// weeks. A video that fails for another reason is a [`Signal::Failed`].
    pub fn unavailable(&self, play: PlayId) {
        self.tell(Message::Unavailable(play));
    }

    fn tell(&self, message: Message) {
        if let Some(messages) = self.0.upgrade() {
            // The session ended at this moment, so nobody needs the answer.
            let _ = messages.send(message);
        }
    }
}

impl Session {
    /// Starts to play. `youtube` gives the orders to the browser, and never waits. The caller runs
    /// the future until it ends.
    ///
    /// # Errors
    ///
    /// The system gives no thread, or the library fails.
    pub async fn start(
        library: Library,
        catalog: Vec<(Style, CatalogTrack)>,
        output: impl Output,
        youtube: impl FnMut(Order) + Send + 'static,
    ) -> Result<(Self, impl Future<Output = ()> + Send + 'static), SessionError> {
        let (messages, waiting) = unbounded_channel();
        let reports = messages.downgrade();
        let files = FilePlayer::start(output, move |report| {
            let message = match report {
                Report::Signal(play, signal) => Message::Input(Input::Heard(play, signal)),
                Report::Broken(play, error) => Message::Broken(play, FileProblem::from(&error)),
                Report::Output(result) => {
                    if let Err(error) = &result {
                        eprintln!("The sound output does not work: {error}");
                    }
                    Message::Input(Input::Available(SourceKind::Files, result.is_ok()))
                }
            };
            if let Some(messages) = reports.upgrade() {
                let _ = messages.send(message);
            }
        })?;
        let clock = Clock::start();
        let choice: PlayerChoice = library.preference(PLAYER_CHOICE).await?.unwrap_or_default();
        let heard: BTreeMap<TrackId, u64> = library.preference(HEARD).await?.unwrap_or_default();
        let heard = heard
            .into_iter()
            .map(|(track, seconds)| (track, Duration::from_secs(seconds)))
            // The clock of the system can go back.
            .filter(|(_, time)| *time <= clock.now())
            .collect();
        files.set_volume(choice.volume);
        let conductor = Conductor::new(
            Config::default(),
            clock.start.as_secs(),
            heard,
            choice.volume.clamp(0.0, 1.0),
            choice.wanted,
        );
        let (view, reader) = watch::channel(conductor.view(clock.now()));
        let (pool, tracks) = watch::channel(Arc::default());
        let task = Task {
            library,
            catalog: Arc::new(catalog),
            conductor,
            files,
            youtube,
            clock,
            view,
            pool,
            messages: messages.downgrade(),
            playing: None,
            refresh: Refresh::default(),
            unsaved: None,
        };
        // Until the first sound shows something else, a computer can play files.
        let _ = messages.send(Message::Input(Input::Available(SourceKind::Files, true)));
        let _ = messages.send(Message::Refresh { hurry: true });
        let session = Self {
            messages,
            view: reader,
            pool: tracks,
        };
        Ok((session, task.run(waiting)))
    }

    /// Tells the session what happened.
    pub fn send(&self, input: Input) {
        self.tell(Message::Input(input));
    }

    /// The person changed something about the music, and wants to see it now.
    pub fn music_changed(&self) {
        self.tell(Message::Refresh { hurry: true });
    }

    /// The analysis heard more tracks.
    pub fn music_heard(&self) {
        self.tell(Message::Refresh { hurry: false });
    }

    /// What plays, now and after each change.
    pub fn view(&self) -> watch::Receiver<View> {
        self.view.clone()
    }

    /// All tracks of the person, now and after each change.
    pub fn pool(&self) -> watch::Receiver<Arc<Pool>> {
        self.pool.clone()
    }

    /// The scenes of a book and their music now. Nothing, when another book is open or none.
    pub async fn scenes(&self, book: &BookId) -> Option<BookScenes> {
        let (answer, scenes) = oneshot::channel();
        self.tell(Message::Scenes(answer));
        // No answer comes when the session ended.
        let (open, scenes) = scenes.await.ok()??;
        (open == *book).then_some(scenes)
    }

    /// The name of the character that the open book names in a place, in a form that the person met
    /// already.
    pub async fn name_at(&self, place: Locator) -> Option<String> {
        let (answer, name) = oneshot::channel();
        self.tell(Message::Name(place, answer));
        // No answer comes when the session ended.
        name.await.ok()?
    }

    /// The way back for the player of the browser. It does not keep the session alive.
    pub fn reports(&self) -> Reports {
        Reports(self.messages.downgrade())
    }

    fn tell(&self, message: Message) {
        if self.messages.send(message).is_err() {
            eprintln!("The session of the music ended.");
        }
    }
}

/// The session cannot start.
#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    /// The system gives no thread.
    #[error(transparent)]
    Io(#[from] io::Error),
    /// The library fails.
    #[error(transparent)]
    Library(#[from] LibraryError),
}

/// The time since 1970, which never goes back while the app runs.
struct Clock {
    start: Duration,
    since: Instant,
}

impl Clock {
    fn start() -> Self {
        Self {
            start: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default(),
            since: Instant::now(),
        }
    }

    fn now(&self) -> Duration {
        self.start + self.since.elapsed()
    }

    fn at(&self, time: Duration) -> Instant {
        self.since + time.saturating_sub(self.start)
    }
}

/// When the pool loads again.
#[derive(Default)]
struct Refresh {
    is_loading: bool,
    /// Something changed after the current load started, or during the calm.
    is_wanted: bool,
    hurry: bool,
    last: Option<Instant>,
}

impl Refresh {
    fn want(&mut self, hurry: bool) {
        self.is_wanted = true;
        self.hurry |= hurry;
    }

    /// The time of the next load.
    fn due(&self) -> Option<Instant> {
        if !self.is_wanted || self.is_loading {
            return None;
        }
        match self.last {
            Some(last) if !self.hurry => Some(last + CALM),
            _ => Some(Instant::now()),
        }
    }

    fn begin(&mut self) {
        *self = Self {
            is_loading: true,
            last: Some(Instant::now()),
            ..Self::default()
        };
    }
}

struct Task<Youtube> {
    library: Library,
    catalog: Arc<Vec<(Style, CatalogTrack)>>,
    conductor: Conductor,
    files: FilePlayer,
    youtube: Youtube,
    clock: Clock,
    view: watch::Sender<View>,
    pool: watch::Sender<Arc<Pool>>,
    messages: tokio::sync::mpsc::WeakUnboundedSender<Message>,
    /// The last source that a player got.
    playing: Option<(PlayId, Source)>,
    refresh: Refresh,
    /// When a new choice about the player must be stored.
    unsaved: Option<Instant>,
}

impl<Youtube: FnMut(Order) + Send> Task<Youtube> {
    async fn run(mut self, mut messages: UnboundedReceiver<Message>) {
        loop {
            let wake = self.conductor.wake();
            let wake = wake.map(|time| self.clock.at(time));
            let refresh = self.refresh.due();
            let unsaved = self.unsaved;
            tokio::select! {
                message = messages.recv() => match message {
                    Some(message) => self.take(message).await,
                    None => break,
                },
                () = sleep_until(wake.unwrap_or_else(Instant::now)), if wake.is_some() => {
                    let orders = self.conductor.tick(self.clock.now());
                    self.give(orders).await;
                }
                () = sleep_until(refresh.unwrap_or_else(Instant::now)), if refresh.is_some() => {
                    self.load();
                }
                () = sleep_until(unsaved.unwrap_or_else(Instant::now)), if unsaved.is_some() => {
                    self.save_choice().await;
                }
            }
            self.save_themes().await;
            let view = self.conductor.view(self.clock.now());
            self.view.send_if_modified(|shown| {
                let is_new = *shown != view;
                *shown = view;
                is_new
            });
        }
        self.save_choice().await;
    }

    async fn take(&mut self, message: Message) {
        match message {
            Message::Input(input) => {
                let is_choice = matches!(input, Input::Volume(_) | Input::Wanted(_));
                let orders = self.conductor.handle(self.clock.now(), input);
                self.give(orders).await;
                if is_choice {
                    self.unsaved = Some(Instant::now() + SETTLED);
                }
            }
            Message::Refresh { hurry } => self.refresh.want(hurry),
            Message::Scenes(answer) => {
                let scenes = self.conductor.scenes(self.clock.now());
                // The one who asked can be gone.
                let _ = answer.send(scenes.map(|(book, scenes)| (book.clone(), scenes)));
            }
            Message::Name(place, answer) => {
                let name = self.conductor.name_at(&place, self.clock.now());
                let _ = answer.send(name.map(str::to_owned));
            }
            Message::Loaded(result) => {
                self.refresh.is_loading = false;
                match result {
                    Ok(pool) => {
                        let pool = Arc::new(pool);
                        self.pool.send_replace(Arc::clone(&pool));
                        let input = Input::Pool(pool);
                        let orders = self.conductor.handle(self.clock.now(), input);
                        self.give(orders).await;
                    }
                    Err(error) => {
                        eprintln!("The tracks cannot be read: {error}");
                        // The next try waits, because the same error can come again.
                        self.refresh.want(false);
                    }
                }
            }
            Message::Broken(play, problem) => {
                let Some(Source::File(file)) = self.source_of(play) else {
                    return;
                };
                if let Err(error) = self.library.save_file_problem(file.0, problem).await {
                    eprintln!("The problem of a file cannot be stored: {error}");
                }
                self.refresh.want(false);
            }
            Message::Unavailable(play) => {
                let Some(Source::Youtube(video)) = self.source_of(play) else {
                    return;
                };
                if let Err(error) = self.save_unavailable(video.clone()).await {
                    eprintln!("A video that is not available cannot be stored: {error}");
                }
                self.refresh.want(true);
                let input = Input::Heard(play, Signal::Failed);
                let orders = self.conductor.handle(self.clock.now(), input);
                self.give(orders).await;
            }
        }
    }

    fn source_of(&self, play: PlayId) -> Option<&Source> {
        let (playing, source) = self.playing.as_ref()?;
        (*playing == play).then_some(source)
    }

    /// Reads the tracks in another task, because a large library takes a moment.
    fn load(&mut self) {
        self.refresh.begin();
        let (library, catalog) = (self.library.clone(), Arc::clone(&self.catalog));
        let now = self.clock.now();
        let messages = self.messages.clone();
        tokio::spawn(async move {
            let result = pool(library, catalog, now).await;
            if let Some(messages) = messages.upgrade() {
                let _ = messages.send(Message::Loaded(result));
            }
        });
    }

    async fn give(&mut self, orders: Vec<(SourceKind, Order)>) {
        for (kind, order) in orders {
            let is_play = matches!(order, Order::Play(_));
            if let Order::Play(start) = &order {
                self.playing = Some((start.play, start.source.clone()));
            }
            match (kind, order) {
                (SourceKind::Files, Order::Play(start)) => self.play_file(start).await,
                (SourceKind::Files, Order::Pause(play)) => self.files.pause(play),
                (SourceKind::Files, Order::Resume(play)) => self.files.resume(play),
                (SourceKind::Files, Order::Stop(play)) => self.files.stop(play),
                (SourceKind::Files, Order::Volume(volume)) => self.files.set_volume(volume),
                (SourceKind::Files, Order::Check) => self.files.check_output(),
                (SourceKind::Youtube, order) => (self.youtube)(order),
            }
            if is_play {
                self.save_heard().await;
            }
        }
    }

    async fn play_file(&mut self, start: Start) {
        let Source::File(file) = start.source else {
            return;
        };
        // A path that is gone still goes to the player, which says that it does not work.
        let path = match self.library.music_file(file.0).await {
            Ok(path) => path.unwrap_or_default(),
            Err(error) => {
                eprintln!("The path of a file cannot be read: {error}");
                std::path::PathBuf::new()
            }
        };
        self.files.play(Request {
            play: start.play,
            path,
            from: start.from,
            volume: start.volume,
            change: start.change,
        });
    }

    async fn save_choice(&mut self) {
        if self.unsaved.take().is_none() {
            return;
        }
        let View { volume, wanted, .. } = self.conductor.view(self.clock.now());
        let choice = PlayerChoice { volume, wanted };
        if let Err(error) = self.library.set_preference(PLAYER_CHOICE, &choice).await {
            eprintln!("The choice of the player cannot be stored: {error}");
        }
    }

    async fn save_unavailable(&mut self, video: VideoId) -> Result<(), LibraryError> {
        let now = self.clock.now();
        let mut videos = unavailable(&self.library, now).await?;
        videos.insert(video, now.as_secs());
        self.library.set_preference(UNAVAILABLE, &videos).await
    }

    /// Stores the themes that the person heard now, so that they stay.
    async fn save_themes(&mut self) {
        for theme in self.conductor.new_themes() {
            let HeardTheme {
                book,
                place,
                tracks,
            } = theme;
            if let Err(error) = self.library.keep_theme(&book, &place, &tracks).await {
                eprintln!("The theme of a character cannot be stored: {error}");
            }
        }
    }

    async fn save_heard(&mut self) {
        let mut heard: Vec<(&TrackId, u64)> = self
            .conductor
            .heard()
            .iter()
            .map(|(track, time)| (track, time.as_secs()))
            .collect();
        heard.sort_unstable_by_key(|(_, seconds)| std::cmp::Reverse(*seconds));
        heard.truncate(MOST_HEARD);
        let heard: BTreeMap<_, _> = heard.into_iter().collect();
        if let Err(error) = self.library.set_preference(HEARD, &heard).await {
            eprintln!("The tracks that were heard cannot be stored: {error}");
        }
    }
}

/// The videos that did not play a short time ago.
async fn unavailable(
    library: &Library,
    now: Duration,
) -> Result<BTreeMap<VideoId, u64>, LibraryError> {
    let stored: Option<BTreeMap<VideoId, u64>> = library.preference(UNAVAILABLE).await?;
    let mut videos = stored.unwrap_or_default();
    videos.retain(|_, since| now.saturating_sub(Duration::from_secs(*since)) < UNAVAILABLE_FOR);
    Ok(videos)
}

/// Every track that can play now, and the ones that the person chose and that are not here.
async fn pool(
    library: Library,
    catalog: Arc<Vec<(Style, CatalogTrack)>>,
    now: Duration,
) -> Result<Pool, LibraryError> {
    let mut local = library.local_tracks().await?;
    local.extend(library.away_tracks().await?);
    let videos = library.videos().await?;
    let choices = library.track_choices().await?;
    let mut pool = Pool::new(&catalog, local, videos, &choices);
    pool.leave_out(&unavailable(&library, now).await?);
    Ok(pool)
}
