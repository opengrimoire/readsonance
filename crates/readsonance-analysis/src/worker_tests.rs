use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use readsonance_book::Limits;
use readsonance_library::SystemTime;
use readsonance_scenes::{Impression, Passage};

use super::*;
use crate::Problem;
use crate::testing::{Folder, calm, epub};

/// How many models are in memory, and the most at one time.
#[derive(Default)]
struct Memory {
    now: AtomicUsize,
    most: AtomicUsize,
}

/// What a fake model did, and how it must behave.
#[derive(Default)]
struct Facts {
    installed: AtomicBool,
    /// The download never ends.
    slow: AtomicBool,
    fails: AtomicBool,
    /// How many passages or windows it got.
    used: AtomicUsize,
}

#[derive(Clone, Default)]
struct FakeModel {
    facts: Arc<Facts>,
    memory: Arc<Memory>,
}

struct FakeOpen(FakeModel);

impl FakeOpen {
    fn work<T>(&self, result: T) -> Result<T, ModelError> {
        if self.0.facts.fails.load(Ordering::SeqCst) {
            return Err(ModelError::Output);
        }
        std::thread::sleep(Duration::from_millis(1));
        self.0.facts.used.fetch_add(1, Ordering::SeqCst);
        Ok(result)
    }
}

impl Drop for FakeOpen {
    fn drop(&mut self) {
        self.0.memory.now.fetch_sub(1, Ordering::SeqCst);
    }
}

impl PassageReader for FakeOpen {
    fn read(&mut self, _: &Passage) -> Result<Impression, ModelError> {
        self.work(calm())
    }
}

impl SoundListener for FakeOpen {
    fn hear(&mut self, _: &[f32]) -> Result<Vec<f32>, ModelError> {
        self.work(vec![1.0; 512])
    }
}

impl FakeModel {
    fn used(&self) -> usize {
        self.facts.used.load(Ordering::SeqCst)
    }
}

impl Model for FakeModel {
    type Open = FakeOpen;

    fn is_installed(&self) -> bool {
        self.facts.installed.load(Ordering::SeqCst)
    }

    fn bytes(&self) -> u64 {
        100
    }

    async fn download(&self, progress: impl Fn(u64)) -> Result<(), AnalysisError> {
        progress(40);
        if self.facts.fails.load(Ordering::SeqCst) {
            return Err(AnalysisError::Answer(503));
        }
        if self.facts.slow.load(Ordering::SeqCst) {
            std::future::pending::<()>().await;
        }
        self.facts.installed.store(true, Ordering::SeqCst);
        Ok(())
    }

    fn open(&self) -> Result<FakeOpen, ModelError> {
        let now = self.memory.now.fetch_add(1, Ordering::SeqCst) + 1;
        self.memory.most.fetch_max(now, Ordering::SeqCst);
        Ok(FakeOpen(self.clone()))
    }

    fn remove(&self) -> Result<(), AnalysisError> {
        self.facts.installed.store(false, Ordering::SeqCst);
        Ok(())
    }
}

struct Setup {
    library: Library,
    book: BookId,
    text: FakeModel,
    audio: FakeModel,
    analysis: Analysis,
    /// The last field, so the folder disappears at the end.
    folder: Folder,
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
        let book = library.add(&file).await.unwrap().added().unwrap().book;
        let text = FakeModel::default();
        let audio = FakeModel {
            memory: Arc::clone(&text.memory),
            ..FakeModel::default()
        };
        for model in [&text, &audio] {
            model.facts.installed.store(installed, Ordering::SeqCst);
        }
        let analysis = start(&library, &text, &audio);
        Self {
            library,
            book,
            text,
            audio,
            analysis,
            folder,
        }
    }

    fn open(&self) {
        self.analysis.open(self.book.clone(), None).unwrap();
    }

    async fn until(&self, is_expected: impl Fn(&Status) -> bool) -> Status {
        until(&self.analysis, Subject::Book, is_expected).await
    }

    async fn until_music(&self, is_expected: impl Fn(&Status) -> bool) -> Status {
        until(&self.analysis, Subject::Music, is_expected).await
    }

    /// Puts copies of a sound of the fixtures in the folder with music, and scans it.
    async fn add_music(&self, sounds: &[(&str, &str)]) {
        let music = self.folder.path().join("music");
        for (sound, name) in sounds {
            let file = music.join(name);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/sounds");
            std::fs::copy(fixtures.join(sound), file).unwrap();
        }
        self.library.add_music_folder(&music).await.unwrap();
        self.library.scan_music(|_| ()).await.unwrap();
        self.analysis.new_music().unwrap();
    }
}

fn start(library: &Library, text: &FakeModel, audio: &FakeModel) -> Analysis {
    let idle = Duration::from_millis(20);
    Analysis::start_with(library.clone(), text.clone(), audio.clone(), idle).unwrap()
}

async fn until(
    analysis: &Analysis,
    subject: Subject,
    is_expected: impl Fn(&Status) -> bool,
) -> Status {
    let mut status = analysis.status(subject);
    let found = timeout(Duration::from_secs(20), status.wait_for(is_expected)).await;
    found.expect("the status never came").unwrap().clone()
}

fn failed(expected: Problem) -> impl Fn(&Status) -> bool {
    move |status| matches!(status, Status::Failed { problem, .. } if *problem == expected)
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
    assert_eq!(setup.text.used(), 10);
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
    setup.analysis.stop(Subject::Book).unwrap();
    setup.until(|status| *status == asks(true)).await;

    let again = start(&setup.library, &setup.text, &setup.audio);
    again.open(setup.book.clone(), None).unwrap();
    until(&again, Subject::Book, |status| *status == asks(true)).await;
    again.resume(Subject::Book).unwrap();
    until(&again, Subject::Book, |status| *status == Status::Complete).await;
}

#[tokio::test]
async fn the_person_can_stop_the_download() {
    let setup = Setup::new(1, false).await;
    setup.text.facts.slow.store(true, Ordering::SeqCst);
    setup.open();
    setup.analysis.resume(Subject::Book).unwrap();
    let downloading = Status::Downloading {
        done: 40,
        total: 100,
    };
    setup.until(|status| *status == downloading).await;
    setup.analysis.stop(Subject::Book).unwrap();
    setup
        .until(|status| matches!(status, Status::NeedsModel { declined: true, .. }))
        .await;
}

#[tokio::test]
async fn stops_and_continues_where_it_was() {
    let setup = Setup::new(200, true).await;
    setup.open();
    setup
        .until(|status| matches!(status, Status::Working { done } if *done > 0.02))
        .await;
    setup.analysis.stop(Subject::Book).unwrap();
    setup.until(|status| *status == Status::Stopped).await;
    assert!(setup.text.used() < 400);
    let partial = setup.analysis.cues().borrow().clone().unwrap();
    assert!(!partial.complete);

    // The app starts again and still knows that the person stopped it.
    let again = start(&setup.library, &setup.text, &setup.audio);
    again.open(setup.book.clone(), None).unwrap();
    until(&again, Subject::Book, |status| *status == Status::Stopped).await;
    again.resume(Subject::Book).unwrap();
    until(&again, Subject::Book, |status| *status == Status::Complete).await;
    assert_eq!(setup.text.used(), 400);
}

#[tokio::test]
async fn the_model_leaves_the_memory_after_the_work() {
    let setup = Setup::new(1, true).await;
    setup.open();
    setup.until(|status| *status == Status::Complete).await;
    for _ in 0..200 {
        if setup.text.memory.now.load(Ordering::SeqCst) == 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the model is still in memory");
}

#[tokio::test]
async fn a_failure_waits_for_the_person() {
    let setup = Setup::new(1, false).await;
    setup.text.facts.fails.store(true, Ordering::SeqCst);
    setup.open();
    setup.analysis.resume(Subject::Book).unwrap();
    setup.until(failed(Problem::Download)).await;
    setup.text.facts.installed.store(true, Ordering::SeqCst);
    setup.analysis.resume(Subject::Book).unwrap();
    setup.until(failed(Problem::Model)).await;
    setup.text.facts.fails.store(false, Ordering::SeqCst);
    setup.analysis.resume(Subject::Book).unwrap();
    setup.until(|status| *status == Status::Complete).await;
}

#[tokio::test]
async fn hears_each_sound_once() {
    let setup = Setup::new(1, true).await;
    assert_eq!(
        *setup.analysis.status(Subject::Music).borrow(),
        Status::Idle
    );
    setup
        .add_music(&[("pcm.wav", "A/one.wav"), ("pcm.wav", "B/two.wav")])
        .await;
    setup
        .until_music(|status| *status == Status::Complete)
        .await;
    assert_eq!(setup.audio.used(), 1, "the second file has the same sound");
    let tracks = setup.library.local_tracks().await.unwrap();
    assert_eq!(tracks.len(), 1);
    assert!(tracks[0].heard.is_some());
}

#[tokio::test]
async fn a_damaged_file_does_not_stop_the_others() {
    let setup = Setup::new(1, true).await;
    let music = setup.folder.path().join("music");
    std::fs::create_dir_all(&music).unwrap();
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/sounds");
    let mut sound = std::fs::read(fixtures.join("flac.flac")).unwrap();
    // The start of the file is right, and the sound after it is not.
    let half = sound.len() / 2;
    sound[half..].fill(0);
    std::fs::write(music.join("damaged.flac"), sound).unwrap();
    setup.add_music(&[("pcm.wav", "one.wav")]).await;
    setup
        .until_music(|status| *status == Status::Complete)
        .await;
    let count = setup.library.music_count().await.unwrap();
    assert_eq!(count.heard, count.tracks);
    assert!(count.heard >= 1);
}

#[tokio::test]
async fn the_next_pages_come_before_the_music_and_the_music_before_the_rest() {
    // 100 words in each passage, so 69 passages are 30 minutes.
    let setup = Setup::new(200, true).await;
    setup.audio.facts.fails.store(true, Ordering::SeqCst);
    setup.add_music(&[("pcm.wav", "one.wav")]).await;
    setup.until_music(failed(Problem::Model)).await;
    setup.audio.facts.fails.store(false, Ordering::SeqCst);

    setup.open();
    setup
        .until(|status| matches!(status, Status::Working { done } if *done > 0.01))
        .await;
    setup.analysis.resume(Subject::Music).unwrap();
    setup
        .until_music(|status| matches!(status, Status::Waiting { .. }))
        .await;
    setup
        .until_music(|status| *status == Status::Complete)
        .await;
    let read = setup.text.used();
    assert!(
        (69..400).contains(&read),
        "{read} passages before the music"
    );
    setup.until(|status| *status == Status::Complete).await;
    assert_eq!(setup.text.used(), 400);
    assert_eq!(setup.text.memory.most.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn each_model_has_its_own_choice() {
    let setup = Setup::new(1, false).await;
    setup.add_music(&[("pcm.wav", "one.wav")]).await;
    setup.open();
    let asks = |status: &Status| matches!(status, Status::NeedsModel { .. });
    setup.until(asks).await;
    setup.until_music(asks).await;
    setup.analysis.resume(Subject::Music).unwrap();
    setup
        .until_music(|status| *status == Status::Complete)
        .await;
    setup.until(asks).await;
}

#[tokio::test]
async fn a_removed_folder_ends_the_work() {
    let setup = Setup::new(1, true).await;
    setup.analysis.stop(Subject::Music).unwrap();
    setup.add_music(&[("pcm.wav", "one.wav")]).await;
    setup.until_music(|status| *status == Status::Stopped).await;
    let folder = setup.library.music_folders().await.unwrap()[0].id;
    setup.library.remove_music_folder(folder).await.unwrap();
    setup.analysis.new_music().unwrap();
    setup.until_music(|status| *status == Status::Idle).await;
}
