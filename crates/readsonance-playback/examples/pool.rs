//! Measures how much space a large music folder needs, and how long its tracks take to load.
//!
//! `cargo run --release -p readsonance-playback --example pool -- FOLDER [TRACKS]` fills an empty
//! folder with copies of a small sound of the fixtures, with an invented analysis for each.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::time::Instant;

use readsonance_book::Limits;
use readsonance_library::{Library, SystemTime};
use readsonance_music::catalog::starter;
use readsonance_music::sound::{SoundId, listen};
use readsonance_music::{SoundVector, TrackAnalysis, WINDOWS};
use readsonance_playback::Pool;

const TRACKS: usize = 2_000;
const TRACKS_PER_ALBUM: usize = 25;
/// Length of the vector of the sound model.
const DIMENSIONS: usize = 512;
/// A sound without a title in the file, so that the name of each copy counts.
const SOUND: &str = "../../fixtures/sounds/vorbis.mka";

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = std::env::args().skip(1);
    let root = PathBuf::from(arguments.next().ok_or("a folder is missing")?);
    let count = arguments.next().map_or(Ok(TRACKS), |count| count.parse())?;
    if root
        .read_dir()
        .is_ok_and(|mut entries| entries.next().is_some())
    {
        return Err("the folder is not empty".into());
    }
    let music = root.join("music");
    let sound = Path::new(env!("CARGO_MANIFEST_DIR")).join(SOUND);
    for number in 0..count {
        let album = music.join(format!("Album {} Soundtrack", number / TRACKS_PER_ALBUM));
        std::fs::create_dir_all(&album)?;
        std::fs::copy(
            &sound,
            album.join(format!("{number:05} Night battle {number}.mka")),
        )?;
    }

    let library = Library::open(&root.join("library"), Limits::default(), SystemTime).await?;
    library.add_music_folder(&music).await?;
    let start = Instant::now();
    library.scan_music(|_| {}).await?;
    println!("scan of {count} files: {:?}", start.elapsed());
    let start = Instant::now();
    library.scan_music(|_| {}).await?;
    println!("scan without changes: {:?}", start.elapsed());
    report("before the analysis", &library).await?;

    let signal = listen(&sound, WINDOWS)?.signal;
    for (number, file) in library.unheard_files().await?.iter().enumerate() {
        let id = SoundId::try_from(format!("{number:064x}"))?;
        library.save_sound(file.file, &id).await?;
        let wave: Vec<f32> = (0..DIMENSIONS)
            .map(|place| ((number + 1) as f32 * place as f32).sin())
            .collect();
        let analysis = TrackAnalysis {
            seconds: 120.0,
            volume: -20.0,
            signal: signal.clone(),
            vector: SoundVector::from_windows(&[wave]).ok_or("the model has another length")?,
        };
        library.save_track_analysis(&id, &analysis).await?;
    }
    report("after the analysis", &library).await
}

async fn report(name: &str, library: &Library) -> Result<(), Box<dyn Error>> {
    let catalog = starter()?;
    let start = Instant::now();
    let tracks = library.local_tracks().await?;
    let read = start.elapsed();
    let choices = library.track_choices().await?;
    let pool = Pool::new(&catalog, tracks, vec![], &choices);
    println!(
        "{name}: {} tracks, read in {read:?}, ready in {:?}",
        pool.tracks().len(),
        start.elapsed()
    );
    Ok(())
}
