use std::sync::Arc;
use std::time::Duration;

use readsonance_book::Locator;
use readsonance_library::{BookId, Library};
use readsonance_models::{ModelError, give_way, release_memory};
use readsonance_scenes::{CueSheet, method};
use serde::Serialize;
use tokio::sync::mpsc::error::TryRecvError;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::watch;
use tokio::time::timeout;

use crate::job::Job;
use crate::{AnalysisError, PassageReader, TextModel};

/// How long the model stays in memory without work.
const IDLE: Duration = Duration::from_secs(60);
/// How many passages the worker reads before it stores and shows them.
const BATCH: usize = 4;
/// The choice of the person about the analysis, in the library.
const WANTED: &str = "analysis";

/// What the analysis does now.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum Status {
    /// No book is open.
    Idle,
    /// The model is not on the device, and the person must decide.
    NeedsModel {
        /// Size of the download.
        bytes: u64,
        /// The person already said no, so the app does not ask again.
        declined: bool,
    },
    /// The model is on its way.
    Downloading {
        /// Bytes on the device.
        done: u64,
        /// Bytes of all files.
        total: u64,
    },
    /// It reads the open book.
    Reading {
        /// The part of the words that is read, from 0 to 1.
        done: f32,
    },
    /// The person stopped it.
    Stopped,
    /// The open book is complete.
    Complete,
    /// It cannot continue until the person tries again.
    Failed {
        /// The kind of problem.
        problem: Problem,
        /// The technical reason.
        detail: String,
    },
}

/// What stopped the analysis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Problem {
    /// The model cannot be downloaded.
    Download,
    /// A file cannot be read or written.
    Disk,
    /// The model does not work on this device.
    Model,
    /// The book cannot be analyzed.
    Book,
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
    Start,
    Stop,
}

/// The analysis that runs in the background. It ends when this value is dropped.
pub struct Analysis {
    commands: UnboundedSender<Command>,
    status: watch::Receiver<Status>,
    cues: watch::Receiver<Option<Cues>>,
}

impl Analysis {
    /// Starts the thread of the analysis.
    ///
    /// # Errors
    ///
    /// The system cannot start a thread.
    pub fn start(library: Library, model: impl TextModel) -> std::io::Result<Self> {
        Self::start_with(library, model, IDLE)
    }

    fn start_with(
        library: Library,
        model: impl TextModel,
        idle: Duration,
    ) -> std::io::Result<Self> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let (commands, waiting) = unbounded_channel();
        let (status, status_reader) = watch::channel(Status::Idle);
        let (cues, cues_reader) = watch::channel(None);
        std::thread::Builder::new()
            .name("analysis".to_owned())
            .spawn(move || {
                if let Err(error) = give_way() {
                    eprintln!("The analysis runs with the normal priority: {error}");
                }
                let worker = Worker {
                    library,
                    model: Arc::new(model),
                    idle,
                    commands: waiting,
                    status,
                    cues,
                    wanted: None,
                    reader: None,
                    open: None,
                    failure: None,
                };
                runtime.block_on(worker.run());
            })?;
        Ok(Self {
            commands,
            status: status_reader,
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

    /// The person wants the analysis. It downloads the model when it is missing.
    ///
    /// # Errors
    ///
    /// The thread is gone.
    pub fn resume(&self) -> Result<(), AnalysisError> {
        self.send(Command::Start)
    }

    /// The person does not want the analysis now. What is done stays.
    ///
    /// # Errors
    ///
    /// The thread is gone.
    pub fn stop(&self) -> Result<(), AnalysisError> {
        self.send(Command::Stop)
    }

    /// The status, now and after each change.
    pub fn status(&self) -> watch::Receiver<Status> {
        self.status.clone()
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

/// What the worker does next. It follows from the facts that the worker keeps, so the two never
/// disagree.
enum Step {
    /// Wait for a command.
    Wait(Status),
    Download,
    Read,
}

struct Worker<Model: TextModel> {
    library: Library,
    model: Arc<Model>,
    idle: Duration,
    commands: UnboundedReceiver<Command>,
    status: watch::Sender<Status>,
    cues: watch::Sender<Option<Cues>>,
    /// The choice of the person, or `None` before the first one.
    wanted: Option<bool>,
    /// The model, while it is in memory.
    reader: Option<Model::Reader>,
    open: Option<OpenBook>,
    /// The last problem, until the person tries again or opens a book.
    failure: Option<(Problem, String)>,
}

impl<Model: TextModel> Worker<Model> {
    async fn run(mut self) {
        match self.library.preference(WANTED).await {
            Ok(wanted) => self.wanted = wanted,
            Err(error) => self.fail(&error.into()),
        }
        loop {
            let result = match self.step() {
                Step::Wait(status) => {
                    self.show(status);
                    let Some(command) = self.wait().await else {
                        return;
                    };
                    self.obey(command).await
                }
                Step::Download => match self.download().await {
                    Some(result) => result,
                    None => return,
                },
                Step::Read => match self.commands.try_recv() {
                    Ok(command) => self.obey(command).await,
                    Err(TryRecvError::Empty) => self.read().await,
                    Err(TryRecvError::Disconnected) => return,
                },
            };
            if let Err(error) = result {
                self.fail(&error);
            }
        }
    }

    fn step(&self) -> Step {
        let Some(open) = &self.open else {
            return Step::Wait(Status::Idle);
        };
        if matches!(open.work, Work::Complete) {
            return Step::Wait(Status::Complete);
        }
        if let Some((problem, detail)) = &self.failure {
            return Step::Wait(Status::Failed {
                problem: *problem,
                detail: detail.clone(),
            });
        }
        match (self.model.is_installed(), self.wanted) {
            (true, Some(false)) => Step::Wait(Status::Stopped),
            (true, _) => Step::Read,
            (false, Some(true)) => Step::Download,
            (false, wanted) => Step::Wait(Status::NeedsModel {
                bytes: self.model.bytes(),
                declined: wanted == Some(false),
            }),
        }
    }

    /// The next command, or `None` when the app is gone. The model leaves the memory after some
    /// time without work.
    async fn wait(&mut self) -> Option<Command> {
        if self.reader.is_some() {
            if let Ok(command) = timeout(self.idle, self.commands.recv()).await {
                return command;
            }
            self.reader = None;
            release_memory();
        }
        self.commands.recv().await
    }

    async fn obey(&mut self, command: Command) -> Result<(), AnalysisError> {
        match command {
            Command::Open(id, place) => {
                self.leave().await?;
                self.failure = None;
                let sheet = self.library.cue_sheet(&id, method()).await?;
                let mut work = Work::Waiting;
                if let Some(sheet) = sheet {
                    work = Work::Complete;
                    self.cues.send_replace(Some(Cues {
                        book: id.clone(),
                        sheet,
                        complete: true,
                    }));
                }
                self.open = Some(OpenBook { id, place, work });
            }
            Command::Close => self.leave().await?,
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
            Command::Start => {
                self.failure = None;
                self.choose(true).await?;
            }
            Command::Stop => {
                self.choose(false).await?;
                self.save().await?;
            }
        }
        Ok(())
    }

    async fn choose(&mut self, wanted: bool) -> Result<(), AnalysisError> {
        self.wanted = Some(wanted);
        Ok(self.library.set_preference(WANTED, &wanted).await?)
    }

    /// Stores the work and forgets the open book.
    async fn leave(&mut self) -> Result<(), AnalysisError> {
        let saved = self.save().await;
        self.open = None;
        self.cues.send_replace(None);
        saved
    }

    /// Downloads the model and still obeys the commands. The result is `None` when the app is gone.
    async fn download(&mut self) -> Option<Result<(), AnalysisError>> {
        let model = Arc::clone(&self.model);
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
                    if let Err(error) = self.obey(command?).await {
                        return Some(Err(error));
                    }
                    if !matches!(self.step(), Step::Download) {
                        return Some(Ok(()));
                    }
                }
                _ = progress.changed() => {
                    let done = *progress.borrow_and_update();
                    self.show(Status::Downloading { done, total });
                }
            }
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
                let job = Box::new(Job::new(book, open.place.as_ref(), &stored));
                let done = job.done();
                open.work = Work::Reading(job);
                self.show(Status::Reading { done });
                self.publish();
                return Ok(());
            }
        };
        let Some((index, passage)) = job.next() else {
            return self.complete().await;
        };
        let reader = match &mut self.reader {
            Some(reader) => reader,
            None => {
                let reader = self.model.open()?;
                // The runtime reads the file into copies that it does not keep.
                release_memory();
                self.reader.insert(reader)
            }
        };
        let impression = reader.read(passage)?;
        job.keep(index, impression);
        let (done, unsaved) = (job.done(), job.unsaved());
        self.show(Status::Reading { done });
        if unsaved >= BATCH {
            self.save().await?;
            self.publish();
        }
        Ok(())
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

    fn fail(&mut self, error: &AnalysisError) {
        let problem = match error {
            AnalysisError::Network(_) | AnalysisError::Answer(_) | AnalysisError::Damaged => {
                Problem::Download
            }
            AnalysisError::Io { .. } => Problem::Disk,
            AnalysisError::Model(_) => Problem::Model,
            AnalysisError::Library(_) | AnalysisError::Gone => Problem::Book,
        };
        let mut detail = error.to_string();
        if matches!(error, AnalysisError::Model(ModelError::Hash { .. })) {
            // The next try downloads it again.
            if let Err(error) = self.model.remove() {
                detail = format!("{detail}, and {error}");
            }
        }
        self.failure = Some((problem, detail));
    }

    fn show(&self, status: Status) {
        self.status.send_if_modified(|current| {
            let is_new = *current != status;
            *current = status;
            is_new
        });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use readsonance_book::Limits;
    use readsonance_library::SystemTime;
    use readsonance_scenes::{Impression, Passage};

    use super::*;
    use crate::testing::{Folder, calm, epub};

    /// What the fake model did, and how it must behave.
    #[derive(Default)]
    struct Facts {
        installed: AtomicBool,
        /// The download never ends.
        slow: AtomicBool,
        fails: AtomicBool,
        read: AtomicUsize,
        in_memory: AtomicUsize,
    }

    #[derive(Clone, Default)]
    struct FakeModel(Arc<Facts>);

    struct FakeReader(Arc<Facts>);

    impl Drop for FakeReader {
        fn drop(&mut self) {
            self.0.in_memory.fetch_sub(1, Ordering::SeqCst);
        }
    }

    impl PassageReader for FakeReader {
        fn read(&mut self, _: &Passage) -> Result<Impression, ModelError> {
            if self.0.fails.load(Ordering::SeqCst) {
                return Err(ModelError::Output);
            }
            std::thread::sleep(Duration::from_millis(1));
            self.0.read.fetch_add(1, Ordering::SeqCst);
            Ok(calm())
        }
    }

    impl TextModel for FakeModel {
        type Reader = FakeReader;

        fn is_installed(&self) -> bool {
            self.0.installed.load(Ordering::SeqCst)
        }

        fn bytes(&self) -> u64 {
            100
        }

        async fn download(&self, progress: impl Fn(u64)) -> Result<(), AnalysisError> {
            progress(40);
            if self.0.fails.load(Ordering::SeqCst) {
                return Err(AnalysisError::Answer(503));
            }
            if self.0.slow.load(Ordering::SeqCst) {
                std::future::pending::<()>().await;
            }
            self.0.installed.store(true, Ordering::SeqCst);
            Ok(())
        }

        fn open(&self) -> Result<FakeReader, ModelError> {
            self.0.in_memory.fetch_add(1, Ordering::SeqCst);
            Ok(FakeReader(Arc::clone(&self.0)))
        }

        fn remove(&self) -> Result<(), AnalysisError> {
            self.0.installed.store(false, Ordering::SeqCst);
            Ok(())
        }
    }

    struct Setup {
        library: Library,
        book: BookId,
        model: FakeModel,
        analysis: Analysis,
        /// The last field, so the folder disappears at the end.
        _folder: Folder,
    }

    impl Setup {
        async fn new(passages: usize, installed: bool) -> Self {
            let folder = Folder::new();
            let file = folder.path().join("book.epub");
            std::fs::write(&file, epub(2, passages)).unwrap();
            let path = folder.path().join("library");
            let library = Library::open(&path, Limits::default(), SystemTime)
                .await
                .unwrap();
            let book = library.add(&file).await.unwrap().book;
            let model = FakeModel::default();
            model.0.installed.store(installed, Ordering::SeqCst);
            let analysis = start(&library, &model);
            Self {
                library,
                book,
                model,
                analysis,
                _folder: folder,
            }
        }

        fn open(&self) {
            self.analysis.open(self.book.clone(), None).unwrap();
        }

        async fn until(&self, is_expected: impl Fn(&Status) -> bool) -> Status {
            until(&self.analysis, is_expected).await
        }
    }

    fn start(library: &Library, model: &FakeModel) -> Analysis {
        let idle = Duration::from_millis(20);
        Analysis::start_with(library.clone(), model.clone(), idle).unwrap()
    }

    async fn until(analysis: &Analysis, is_expected: impl Fn(&Status) -> bool) -> Status {
        let mut status = analysis.status();
        let found = timeout(Duration::from_secs(20), status.wait_for(is_expected)).await;
        found.expect("the status never came").unwrap().clone()
    }

    #[tokio::test]
    async fn analyzes_a_book_once() {
        let setup = Setup::new(5, true).await;
        setup.open();
        setup.until(|status| *status == Status::Complete).await;
        let cues = setup.analysis.cues().borrow().clone().unwrap();
        assert!(cues.complete);
        assert_eq!(cues.book, setup.book);
        let words: u32 = cues.sheet.scenes.iter().map(|scene| scene.words).sum();
        assert_eq!(words, 1000);

        setup.analysis.close().unwrap();
        setup.until(|status| *status == Status::Idle).await;
        assert_eq!(*setup.analysis.cues().borrow(), None);
        setup.open();
        setup.until(|status| *status == Status::Complete).await;
        assert_eq!(setup.analysis.cues().borrow().as_ref(), Some(&cues));
        assert_eq!(setup.model.0.read.load(Ordering::SeqCst), 10);
    }

    #[tokio::test]
    async fn asks_before_the_download_and_only_once() {
        let setup = Setup::new(1, false).await;
        setup.open();
        let asks = |declined| Status::NeedsModel {
            bytes: 100,
            declined,
        };
        setup.until(|status| *status == asks(false)).await;
        setup.analysis.stop().unwrap();
        setup.until(|status| *status == asks(true)).await;

        let again = start(&setup.library, &setup.model);
        again.open(setup.book.clone(), None).unwrap();
        until(&again, |status| *status == asks(true)).await;
        again.resume().unwrap();
        until(&again, |status| *status == Status::Complete).await;
    }

    #[tokio::test]
    async fn the_person_can_stop_the_download() {
        let setup = Setup::new(1, false).await;
        setup.model.0.slow.store(true, Ordering::SeqCst);
        setup.open();
        setup.analysis.resume().unwrap();
        let downloading = Status::Downloading {
            done: 40,
            total: 100,
        };
        setup.until(|status| *status == downloading).await;
        setup.analysis.stop().unwrap();
        setup
            .until(|status| matches!(status, Status::NeedsModel { declined: true, .. }))
            .await;
    }

    #[tokio::test]
    async fn stops_and_continues_where_it_was() {
        let setup = Setup::new(200, true).await;
        setup.open();
        setup
            .until(|status| matches!(status, Status::Reading { done } if *done > 0.02))
            .await;
        setup.analysis.stop().unwrap();
        setup.until(|status| *status == Status::Stopped).await;
        let read = setup.model.0.read.load(Ordering::SeqCst);
        assert!(read < 400);
        let partial = setup.analysis.cues().borrow().clone().unwrap();
        assert!(!partial.complete);

        // The app starts again and still knows that the person stopped it.
        let again = start(&setup.library, &setup.model);
        again.open(setup.book.clone(), None).unwrap();
        until(&again, |status| *status == Status::Stopped).await;
        again.resume().unwrap();
        until(&again, |status| *status == Status::Complete).await;
        assert_eq!(setup.model.0.read.load(Ordering::SeqCst), 400);
    }

    #[tokio::test]
    async fn the_model_leaves_the_memory_after_the_work() {
        let setup = Setup::new(1, true).await;
        setup.open();
        setup.until(|status| *status == Status::Complete).await;
        for _ in 0..200 {
            if setup.model.0.in_memory.load(Ordering::SeqCst) == 0 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("the model is still in memory");
    }

    #[tokio::test]
    async fn a_failure_waits_for_the_person() {
        let setup = Setup::new(1, false).await;
        setup.model.0.fails.store(true, Ordering::SeqCst);
        setup.open();
        setup.analysis.resume().unwrap();
        let failed = |expected| move |status: &Status| matches!(status, Status::Failed { problem, .. } if *problem == expected);
        setup.until(failed(Problem::Download)).await;
        setup.model.0.installed.store(true, Ordering::SeqCst);
        setup.analysis.resume().unwrap();
        setup.until(failed(Problem::Model)).await;
        setup.model.0.fails.store(false, Ordering::SeqCst);
        setup.analysis.resume().unwrap();
        setup.until(|status| *status == Status::Complete).await;
    }
}
