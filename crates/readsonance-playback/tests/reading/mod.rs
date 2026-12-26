//! A person who reads a real book with music. The library, the analysis, the scenes and the choices
//! are the real ones. Only the model that reads the text is false: it knows one feeling for each
//! chapter.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, create_dir_all, read, read_dir, remove_dir_all, write};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use readsonance_analysis::{Analysis, AnalysisError, Model, PassageReader, SoundListener, Subject};
use readsonance_book::{Limits, Locator};
use readsonance_director::{Config, SourceKind};
use readsonance_library::{BookId, Library, SystemTime};
use readsonance_models::ModelError;
use readsonance_music::Tag;
use readsonance_music::catalog::{CatalogTrack, read_catalog};
use readsonance_music::vocabulary::{Function, Style};
use readsonance_playback::{Conductor, Input, Order, Pool};
use readsonance_scenes::{CueSheet, Impression, Passage};
use zip::write::{SimpleFileOptions, ZipWriter};

/// How many scenes the book has: one for each chapter.
pub const SCENES: usize = 3;
/// The length of the music files, in seconds.
pub const FILE_SECONDS: u32 = 300;
/// The album of every track. Its folder has the music files, which have no labels.
const ALBUM: &str = "The long way";
/// Counted characters on one screen.
const SCREEN: u32 = 1000;
/// Long enough for a very busy computer.
const DEADLINE: Duration = Duration::from_secs(60);

/// Mood, energy, tension and function of each chapter, and of the music made for it.
const FEELINGS: [(f32, f32, f32, Function, &str); SCENES] = [
    (0.7, 0.1, 0.05, Function::Rest, "rest"),
    (-0.8, 0.2, 0.4, Function::Grief, "grief"),
    (-0.1, 0.9, 0.8, Function::Chase, "chase"),
];

/// The function of the music that a scene needs.
pub fn function(scene: usize) -> Function {
    FEELINGS[scene].3
}

/// One track that the person can hear.
pub struct Music {
    pub title: String,
    /// The scene that it was made for.
    pub scene: usize,
    /// The video of the catalog.
    pub video: String,
    /// Whether the person has a file of it.
    pub has_file: bool,
}

impl Music {
    fn in_catalog(&self) -> (Style, CatalogTrack) {
        let (mood, energy, tension, _, function) = FEELINGS[self.scene];
        let id: String = self.title.to_lowercase().replace(' ', "");
        let line = format!(
            r#"{{"id":"{id:0<12}","title":"{}","artist":"Somebody","work":"{ALBUM}","links":[{{"youtube":"{}"}}],"claims":{{"assistant":{{"tags":{{"mood":{mood},"energy":{energy},"tension":{tension},"functions":{{"{function}":1}}}},"vocals":"none"}}}}}}"#,
            self.title, self.video,
        );
        (Style::Game, read_catalog(&line).unwrap().remove(0))
    }
}

/// The false model. It is already on the device, so nothing needs the network.
struct Feelings;

impl PassageReader for Feelings {
    fn read(&mut self, passage: &Passage) -> Result<Impression, ModelError> {
        let (mood, energy, tension, function, _) = FEELINGS[passage.section as usize];
        Ok(Impression::with(&[
            (Tag::Mood, mood),
            (Tag::Energy, energy),
            (Tag::Tension, tension),
            (Tag::Function(function), 1.0),
        ]))
    }
}

impl Model for Feelings {
    type Open = Self;

    fn is_installed(&self) -> bool {
        true
    }

    fn bytes(&self) -> u64 {
        0
    }

    async fn download(&self, _: impl Fn(u64)) -> Result<(), AnalysisError> {
        Ok(())
    }

    fn open(&self) -> Result<Self, ModelError> {
        Ok(Self)
    }

    fn remove(&self) -> Result<(), AnalysisError> {
        Ok(())
    }
}

/// The person did not get the model that hears, so it is never opened.
struct Nothing;

impl SoundListener for Nothing {
    fn hear(&mut self, _: &[f32]) -> Result<Vec<f32>, ModelError> {
        Err(ModelError::Output)
    }
}

impl Model for Nothing {
    type Open = Self;

    fn is_installed(&self) -> bool {
        false
    }

    fn bytes(&self) -> u64 {
        0
    }

    async fn download(&self, _: impl Fn(u64)) -> Result<(), AnalysisError> {
        Err(AnalysisError::Answer(404))
    }

    fn open(&self) -> Result<Self, ModelError> {
        Err(ModelError::Output)
    }

    fn remove(&self) -> Result<(), AnalysisError> {
        Ok(())
    }
}

/// An open book, with everything that decides what plays.
pub struct Reading {
    pub conductor: Conductor,

    pub sheet: CueSheet,
    /// The length of each chapter, in counted characters.
    pub chapters: Vec<u32>,
    book: BookId,
}

impl Reading {
    /// Adds the book and the music to an empty library, analyzes the book and turns the music on.
    pub async fn start(
        root: &Path,
        music: &[Music],
        players: &[SourceKind],
        now: Duration,
    ) -> Self {
        let _ = remove_dir_all(root);
        let folder = root.join("music");
        create_dir_all(folder.join(ALBUM)).unwrap();
        for (number, track) in music.iter().enumerate().filter(|(_, track)| track.has_file) {
            let name = format!("{ALBUM}/{}.wav", track.title);
            write(folder.join(name), sound(number)).unwrap();
        }
        let library = Library::open(&root.join("library"), Limits::default(), SystemTime)
            .await
            .unwrap();
        library.add_music_folder(&folder).await.unwrap();
        library.scan_music(|_| {}).await.unwrap();
        let file = root.join("alice.epub");
        pack("alice", &file);
        let book = library.add(&file).await.unwrap().added().unwrap().book;
        let contents = library.contents(&book).await.unwrap();
        let sheet = analyzed(&library, &book).await;

        let catalog: Vec<_> = music.iter().map(Music::in_catalog).collect();
        let pool = Pool::new(
            &catalog,
            library.local_tracks().await.unwrap(),
            library.videos().await.unwrap(),
            &library.track_choices().await.unwrap(),
        );
        let wanted = [SourceKind::Files, SourceKind::Youtube].into();
        let mut conductor = Conductor::new(Config::default(), 1, BTreeMap::new(), 0.7, wanted);
        let chapters: Vec<_> = contents.sections.iter().map(|part| part.length).collect();
        let mut inputs = vec![Input::Pool(Arc::new(pool))];
        inputs.extend(players.iter().map(|kind| Input::Available(*kind, true)));
        inputs.extend([
            Input::Opened {
                book: book.clone(),
                sections: chapters.clone(),
                choices: library.book_choices(&book).await.unwrap(),
            },
            Input::Cues {
                book: book.clone(),
                sheet: sheet.clone(),
                complete: true,
            },
            Input::Music(true),
        ]);
        for input in inputs {
            conductor.handle(now, input);
        }
        Self {
            conductor,
            sheet,
            chapters,
            book,
        }
    }

    /// The places where the person turns a page: a chapter and a character.
    pub fn screens(&self) -> Vec<(u32, u32)> {
        (0..)
            .zip(&self.chapters)
            .flat_map(|(chapter, length)| {
                let starts = (0..*length).step_by(SCREEN as usize);
                starts.map(move |start| (chapter, start))
            })
            .collect()
    }

    /// Shows a screen.
    pub fn show(
        &mut self,
        now: Duration,
        (chapter, start): (u32, u32),
    ) -> Vec<(SourceKind, Order)> {
        let end = (start + SCREEN).min(self.chapters[chapter as usize]);
        let place = |offset| Locator {
            section: chapter,
            offset,
            context: 0,
        };
        let shown = Input::Shown {
            book: self.book.clone(),
            start: place(start),
            end: place(end),
        };
        self.conductor.handle(now, shown)
    }
}

/// The scenes that the real analysis finds.
async fn analyzed(library: &Library, book: &BookId) -> CueSheet {
    let analysis = Analysis::start(library.clone(), Feelings, Nothing).unwrap();
    analysis.open(book.clone(), None).unwrap();
    analysis.resume(Subject::Book).unwrap();
    let mut cues = analysis.cues();
    let complete = cues.wait_for(|cues| cues.as_ref().is_some_and(|cues| cues.complete));
    let cues = tokio::time::timeout(DEADLINE, complete).await.unwrap();
    cues.unwrap().clone().unwrap().sheet
}

/// A quiet file that is different for each number.
fn sound(number: usize) -> Vec<u8> {
    const RATE: u32 = 8000;
    let size = FILE_SECONDS * RATE;
    let mut bytes = Vec::from(*b"RIFF");
    bytes.extend((36 + size).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16_u32.to_le_bytes());
    // Samples without compression, in one channel.
    bytes.extend([1, 0, 1, 0]);
    // With one byte for each sample, the bytes per second are the same as the rate.
    bytes.extend(RATE.to_le_bytes());
    bytes.extend(RATE.to_le_bytes());
    bytes.extend([1, 0, 8, 0]);
    bytes.extend(b"data");
    bytes.extend(size.to_le_bytes());
    let level = 128 + u8::try_from(number).unwrap();
    bytes.resize(bytes.len() + size as usize, level);
    bytes
}

/// Makes an EPUB file from a book of the fixtures.
fn pack(name: &str, to: &Path) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/books")
        .join(name);
    let mut zip = ZipWriter::new(File::create(to).unwrap());
    let mut waiting: BTreeSet<PathBuf> = [root.clone()].into();
    while let Some(path) = waiting.pop_first() {
        if path.is_dir() {
            waiting.extend(read_dir(&path).unwrap().map(|entry| entry.unwrap().path()));
        } else {
            let inside = path.strip_prefix(&root).unwrap().to_str().unwrap();
            let options = SimpleFileOptions::default();
            zip.start_file(inside.replace('\\', "/"), options).unwrap();
            zip.write_all(&read(&path).unwrap()).unwrap();
        }
    }
    zip.finish().unwrap();
}
