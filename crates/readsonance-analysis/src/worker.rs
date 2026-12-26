use std::sync::Arc;
use std::time::Duration;

use readsonance_book::Locator;
use readsonance_library::{BookId, Library};
use readsonance_models::{ModelError, give_way, release_memory};
use readsonance_music::vocabulary::Tags;
use readsonance_scenes::{CueSheet, method};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::error::TryRecvError;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::watch;
use tokio::time::timeout;

use crate::access::{Access, Gate, Status};
use crate::job::Job;
use crate::queue::Queue;
use crate::{AnalysisError, Model, PassageReader, SoundListener};

/// How long a model stays in memory without work.
const IDLE: Duration = Duration::from_secs(60);
/// How many passages the worker reads before it stores and shows them.
const BATCH: usize = 4;
/// The choices of the person about the two models, in the library.
const BOOK_CHOICE: &str = "analysis";
const MUSIC_CHOICE: &str = "music-analysis";
/// A usual reading speed, to turn words into time.
const WORDS_PER_MINUTE: usize = 230;
/// The book takes the turn when less than this is ready after the person.
const NEAR: usize = 10 * WORDS_PER_MINUTE;
/// The book gives the turn when this is ready after the person.
const FAR: usize = 30 * WORDS_PER_MINUTE;
/// With this many analyzed tracks there is something to choose from, so the rest of the book goes
/// before the rest of the music.
const FIRST_TRACKS: u32 = 50;
/// How many of the next scenes decide which track is next.
const NEXT_SCENES: usize = 5;

/// What an analysis is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Subject {
    /// The open book.
    Book,
    /// The music of this device.
    Music,
}

/// The scenes of the open book.
#[derive(Clone, Debug, PartialEq)]
pub struct Cues {
    /// The book.
    pub book: BookId,
    /// The scenes that are known.
    pub sheet: CueSheet,
    /// Whether they cover the whole book. If not, the last scenes can still change.
    pub complete: bool,
}

enum Command {
    Open(BookId, Option<Locator>),
    Close,
    Moved(BookId, Locator),
    Start(Subject),
    Stop(Subject),
    NewMusic,
}

/// The analysis that runs in the background. It ends when the last copy is dropped.
#[derive(Clone)]
pub struct Analysis {
    commands: UnboundedSender<Command>,
    book: watch::Receiver<Status>,
    music: watch::Receiver<Status>,
    cues: watch::Receiver<Option<Cues>>,
}

impl Analysis {
    /// Starts the thread of the analysis, with the model that reads and the model that hears.
    ///
    /// # Errors
    ///
    /// The system cannot start a thread.
    pub fn start<Text, Audio>(library: Library, text: Text, audio: Audio) -> std::io::Result<Self>
    where
        Text: Model<Open: PassageReader>,
        Audio: Model<Open: SoundListener>,
    {
        Self::start_with(library, text, audio, IDLE)
    }

    fn start_with<Text, Audio>(
        library: Library,
        text: Text,
        audio: Audio,
        idle: Duration,
    ) -> std::io::Result<Self>
    where
        Text: Model<Open: PassageReader>,
        Audio: Model<Open: SoundListener>,
    {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let (commands, waiting) = unbounded_channel();
        let (book_status, book) = watch::channel(Status::Idle);
        let (music_status, music) = watch::channel(Status::Idle);
        let (cues, cues_reader) = watch::channel(None);
        std::thread::Builder::new()
            .name("analysis".to_owned())
            .spawn(move || {
                if let Err(error) = give_way() {
                    eprintln!("The analysis runs with the normal priority: {error}");
                }
                let worker = Worker {
                    library,
                    idle,
                    commands: waiting,
                    text: Access::new(text, BOOK_CHOICE),
                    audio: Access::new(audio, MUSIC_CHOICE),
                    loaded: Loaded::Nothing,
                    turn: Subject::Book,
                    open: None,
                    queue: Queue::default(),
                    book_status,
                    music_status,
                    cues,
                };
                runtime.block_on(worker.run());
            })?;
        Ok(Self {
            commands,
            book,
            music,
            cues: cues_reader,
        })
    }

    /// Follows a book from a place.
    ///
    /// # Errors
    ///
    /// The thread is gone. This is the same for all commands.
    pub fn open(&self, book: BookId, place: Option<Locator>) -> Result<(), AnalysisError> {
        self.send(Command::Open(book, place))
    }

    /// Stops following the book.
    ///
    /// # Errors
    ///
    /// The thread is gone.
    pub fn close(&self) -> Result<(), AnalysisError> {
        self.send(Command::Close)
    }

    /// Follows the person to another place of a book. Nothing happens when it is not the open one.
    ///
    /// # Errors
    ///
    /// The thread is gone.
    pub fn moved(&self, book: BookId, place: Locator) -> Result<(), AnalysisError> {
        self.send(Command::Moved(book, place))
    }

    /// Looks for music that is not analyzed. The app calls this after each change of the music.
    ///
    /// # Errors
    ///
    /// The thread is gone.
    pub fn new_music(&self) -> Result<(), AnalysisError> {
        self.send(Command::NewMusic)
    }

    /// The person wants this analysis. It downloads the model when it is missing.
    ///
    /// # Errors
    ///
    /// The thread is gone.
    pub fn resume(&self, subject: Subject) -> Result<(), AnalysisError> {
        self.send(Command::Start(subject))
    }

    /// The person does not want this analysis now. What is done stays.
    ///
    /// # Errors
    ///
    /// The thread is gone.
    pub fn stop(&self, subject: Subject) -> Result<(), AnalysisError> {
        self.send(Command::Stop(subject))
    }

    /// The status of one analysis, now and after each change.
    pub fn status(&self, subject: Subject) -> watch::Receiver<Status> {
        match subject {
            Subject::Book => self.book.clone(),
            Subject::Music => self.music.clone(),
        }
    }

    /// The scenes of the open book, now and after each change.
    pub fn cues(&self) -> watch::Receiver<Option<Cues>> {
        self.cues.clone()
    }

    fn send(&self, command: Command) -> Result<(), AnalysisError> {
        self.commands.send(command).map_err(|_| AnalysisError::Gone)
    }
}

struct OpenBook {
    id: BookId,
    place: Option<Locator>,
    work: Work,
}

/// The analysis of the open book.
enum Work {
    /// Its text is not loaded.
    Waiting,
    Reading(Box<Job>),
    Complete,
}

/// The model in memory. There is never more than one.
enum Loaded<Reader, Listener> {
    Nothing,
    Text(Reader),
    Audio(Listener),
}

impl<Reader, Listener> Loaded<Reader, Listener> {
    fn text(
        &mut self,
        open: impl FnOnce() -> Result<Reader, ModelError>,
    ) -> Result<&mut Reader, ModelError> {
        if !matches!(self, Self::Text(_)) {
            self.free();
            *self = Self::Text(open()?);
            // The runtime reads the file into copies that it does not keep.
            release_memory();
        }
        match self {
            Self::Text(reader) => Ok(reader),
            _ => Err(ModelError::Output),
        }
    }

    fn audio(
        &mut self,
        open: impl FnOnce() -> Result<Listener, ModelError>,
    ) -> Result<&mut Listener, ModelError> {
        if !matches!(self, Self::Audio(_)) {
            self.free();
            *self = Self::Audio(open()?);
            release_memory();
        }
        match self {
            Self::Audio(listener) => Ok(listener),
            _ => Err(ModelError::Output),
        }
    }

    fn free(&mut self) {
        if !matches!(self, Self::Nothing) {
            *self = Self::Nothing;
            release_memory();
        }
    }
}

/// What the worker does next. It follows from the facts that the worker keeps, so the two never
/// disagree.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    /// Wait for a command.
    Wait,
    Download(Subject),
    Work(Subject),
}

struct Worker<Text: Model, Audio: Model> {
    library: Library,
    idle: Duration,
    commands: UnboundedReceiver<Command>,
    text: Access<Text>,
    audio: Access<Audio>,
    loaded: Loaded<Text::Open, Audio::Open>,
    /// Who works when both have work.
    turn: Subject,
    open: Option<OpenBook>,
    queue: Queue,
    book_status: watch::Sender<Status>,
    music_status: watch::Sender<Status>,
    cues: watch::Sender<Option<Cues>>,
}

impl<Text, Audio> Worker<Text, Audio>
where
    Text: Model<Open: PassageReader>,
    Audio: Model<Open: SoundListener>,
{
    async fn run(mut self) {
        self.text.load(&self.library).await;
        self.audio.load(&self.library).await;
        self.load_music().await;
        loop {
            match self.step() {
                Step::Wait => match self.wait().await {
                    Some(command) => self.obey(command).await,
                    None => return,
                },
                Step::Download(subject) => {
                    let result = match subject {
                        Subject::Book => {
                            let model = Arc::clone(&self.text.model);
                            self.download(&*model, subject).await
                        }
                        Subject::Music => {
                            let model = Arc::clone(&self.audio.model);
                            self.download(&*model, subject).await
                        }
                    };
                    match result {
                        Some(result) => self.check(subject, result),
                        None => return,
                    }
                }
                Step::Work(subject) => match self.commands.try_recv() {
                    Ok(command) => self.obey(command).await,
                    Err(TryRecvError::Empty) => {
                        let result = match subject {
                            Subject::Book => self.read().await,
                            Subject::Music => self.hear().await,
                        };
                        self.check(subject, result);
                    }
                    Err(TryRecvError::Disconnected) => return,
                },
            }
        }
    }

    fn check(&mut self, subject: Subject, result: Result<(), AnalysisError>) {
        if let Err(error) = result {
            match subject {
                Subject::Book => self.text.fail(&error),
                Subject::Music => self.audio.fail(&error),
            }
        }
    }

    /// Decides the next step and shows the status of both.
    fn step(&mut self) -> Step {
        let book = match &self.open {
            None => Gate::Closed(Status::Idle),
            Some(open) if matches!(open.work, Work::Complete) => Gate::Closed(Status::Complete),
            Some(_) => self.text.gate(),
        };
        let music = if !self.queue.has_tracks() {
            Gate::Closed(Status::Idle)
        } else if self.queue.is_done() {
            Gate::Closed(Status::Complete)
        } else {
            self.audio.gate()
        };
        let next = match (&book, &music) {
            (Gate::Closed(_), Gate::Closed(_)) => None,
            (_, Gate::Closed(_)) => Some(Subject::Book),
            (Gate::Closed(_), _) => Some(Subject::Music),
            _ => {
                self.turn = self.next_turn();
                Some(self.turn)
            }
        };
        let done = match &self.open {
            Some(OpenBook {
                work: Work::Reading(job),
                ..
            }) => job.done(),
            _ => 0.0,
        };
        let is_next = |subject| next == Some(subject);
        show(&self.book_status, &book, is_next(Subject::Book), done);
        let heard = self.queue.done();
        show(&self.music_status, &music, is_next(Subject::Music), heard);
        match next {
            None => Step::Wait,
            Some(subject) => {
                let gate = match subject {
                    Subject::Book => book,
                    Subject::Music => music,
                };
                match gate {
                    Gate::Download => Step::Download(subject),
                    _ => Step::Work(subject),
                }
            }
        }
    }

    /// The next pages come first, then enough music to choose from, then the rest of the book.
    fn next_turn(&self) -> Subject {
        let ahead = match &self.open {
            Some(OpenBook {
                work: Work::Reading(job),
                ..
            }) => job.words_ahead(),
            _ => 0,
        };
        let is_urgent = ahead < NEAR || (ahead < FAR && self.turn == Subject::Book);
        if is_urgent || self.queue.heard() >= FIRST_TRACKS {
            Subject::Book
        } else {
            Subject::Music
        }
    }

    /// The next command, or `None` when the app is gone. The model leaves the memory after some
    /// time without work.
    async fn wait(&mut self) -> Option<Command> {
        if !matches!(self.loaded, Loaded::Nothing) {
            if let Ok(command) = timeout(self.idle, self.commands.recv()).await {
                return command;
            }
            self.loaded.free();
        }
        self.commands.recv().await
    }

    async fn obey(&mut self, command: Command) {
        match command {
            Command::Open(id, place) => {
                self.leave().await;
                self.text.forget_failure();
                self.turn = Subject::Book;
                let mut work = Work::Waiting;
                match self.library.cue_sheet(&id, method()).await {
                    Ok(Some(sheet)) => {
                        work = Work::Complete;
                        self.cues.send_replace(Some(Cues {
                            book: id.clone(),
                            sheet,
                            complete: true,
                        }));
                    }
                    Ok(None) => {}
                    Err(error) => self.text.fail(&error.into()),
                }
                self.open = Some(OpenBook { id, place, work });
            }
            Command::Close => self.leave().await,
            Command::Moved(book, place) => {
                if let Some(open) = &mut self.open
                    && open.id == book
                {
                    open.place = Some(place);
                    if let Work::Reading(job) = &mut open.work {
                        job.move_to(&place);
                    }
                }
            }
            Command::Start(subject) => self.choose(subject, true).await,
            Command::Stop(subject) => {
                self.choose(subject, false).await;
                if subject == Subject::Book {
                    let saved = self.save().await;
                    self.check(subject, saved);
                }
            }
            Command::NewMusic => self.load_music().await,
        }
    }

    async fn choose(&mut self, subject: Subject, wanted: bool) {
        let result = match subject {
            Subject::Book => self.text.choose(wanted, &self.library).await,
            Subject::Music => self.audio.choose(wanted, &self.library).await,
        };
        self.check(subject, result);
    }

    async fn load_music(&mut self) {
        let result = self.queue.load(&self.library).await;
        self.check(Subject::Music, result);
    }

    /// Stores the work and forgets the open book.
    async fn leave(&mut self) {
        let saved = self.save().await;
        self.check(Subject::Book, saved);
        self.open = None;
        self.cues.send_replace(None);
    }

    /// Downloads a model and still obeys the commands. The result is `None` when the app is gone.
    async fn download(
        &mut self,
        model: &impl Model,
        subject: Subject,
    ) -> Option<Result<(), AnalysisError>> {
        let total = model.bytes();
        let (bytes, mut progress) = watch::channel(0);
        let download = model.download(|done| {
            bytes.send_replace(done);
        });
        tokio::pin!(download);
        loop {
            tokio::select! {
                result = &mut download => return Some(result),
                command = self.commands.recv() => {
                    self.obey(command?).await;
                    if self.step() != Step::Download(subject) {
                        return Some(Ok(()));
                    }
                }
                _ = progress.changed() => {}
            }
            let status = match subject {
                Subject::Book => &self.book_status,
                Subject::Music => &self.music_status,
            };
            let done = *progress.borrow_and_update();
            replace(status, Status::Downloading { done, total });
        }
    }

    /// Reads one passage.
    async fn read(&mut self) -> Result<(), AnalysisError> {
        let Some(open) = &mut self.open else {
            return Ok(());
        };
        let job = match &mut open.work {
            Work::Complete => return Ok(()),
            Work::Reading(job) => job,
            Work::Waiting => {
                let stored = self.library.impressions(&open.id, method()).await?;
                let book = self.library.text(&open.id)?;
                let job = Job::new(book, open.place.as_ref(), &stored);
                open.work = Work::Reading(Box::new(job));
                self.publish();
                return Ok(());
            }
        };
        let Some((index, passage)) = job.next() else {
            return self.complete().await;
        };
        let reader = self.loaded.text(|| self.text.model.open())?;
        let impression = reader.read(passage)?;
        job.keep(index, impression);
        if job.unsaved() >= BATCH {
            self.save().await?;
            self.publish();
        }
        Ok(())
    }

    /// Does a small part of the work of one track.
    async fn hear(&mut self) -> Result<(), AnalysisError> {
        let scenes = self.next_scenes();
        let (loaded, audio) = (&mut self.loaded, &self.audio.model);
        self.queue
            .step(&self.library, &scenes, || loaded.audio(|| audio.open()))
            .await
    }

    /// What the next scenes of the book are like, as far as they are known.
    fn next_scenes(&self) -> Vec<Tags> {
        let place = self.open.as_ref().and_then(|open| open.place);
        let place = place.map_or((0, 0), |place| (place.section, place.offset));
        self.cues.borrow().as_ref().map_or(Vec::new(), |cues| {
            cues.sheet
                .scenes
                .iter()
                .skip_while(|scene| (scene.end.section, scene.end.offset) <= place)
                .take(NEXT_SCENES)
                .map(|scene| scene.tags.clone())
                .collect()
        })
    }

    /// Stores the passages that are read.
    async fn save(&mut self) -> Result<(), AnalysisError> {
        if let Some(OpenBook {
            id,
            work: Work::Reading(job),
            ..
        }) = &mut self.open
            && job.unsaved() > 0
        {
            let impressions = job.take_unsaved();
            self.library
                .save_impressions(id, method(), &impressions)
                .await?;
        }
        Ok(())
    }

    /// Shows the scenes that are known.
    fn publish(&self) {
        if let Some(OpenBook {
            id,
            work: Work::Reading(job),
            ..
        }) = &self.open
        {
            let sheet = job.cues();
            if !sheet.scenes.is_empty() {
                self.cues.send_replace(Some(Cues {
                    book: id.clone(),
                    sheet,
                    complete: false,
                }));
            }
        }
    }

    /// Stores the scenes of the whole book and frees its text.
    async fn complete(&mut self) -> Result<(), AnalysisError> {
        if let Some(open) = &mut self.open
            && let Work::Reading(job) = &open.work
        {
            let sheet = job.cues();
            self.library
                .save_cue_sheet(&open.id, method(), &sheet)
                .await?;
            open.work = Work::Complete;
            self.cues.send_replace(Some(Cues {
                book: open.id.clone(),
                sheet,
                complete: true,
            }));
        }
        Ok(())
    }
}

/// Shows what one analysis does. A download shows its own progress.
fn show(status: &watch::Sender<Status>, gate: &Gate, is_next: bool, done: f32) {
    let new = match gate {
        Gate::Closed(status) => status.clone(),
        Gate::Download if is_next => return,
        Gate::Open if is_next => Status::Working { done },
        _ => Status::Waiting { done },
    };
    replace(status, new);
}

fn replace(status: &watch::Sender<Status>, new: Status) {
    status.send_if_modified(|current| {
        let is_new = *current != new;
        *current = new;
        is_new
    });
}

#[cfg(test)]
#[path = "worker_tests.rs"]
mod tests;
