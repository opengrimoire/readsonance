//! Listens to music files once and keeps what the experiments need, so they do not decode again.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

use readsonance_models::files::AUDIO_MODEL;
use readsonance_models::{AudioEncoder, load_runtime};
use readsonance_music::TrackTags;
use readsonance_music::sound::{Signal, listen};
use serde::{Deserialize, Serialize};

use crate::files::{LabError, read_lines, write_lines};

/// Threads of the model. The rest of the machine stays free.
pub const THREADS: usize = 2;

/// A file to hear.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    id: String,
    path: PathBuf,
}

/// What the lab keeps of one file.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Heard {
    /// ID of the track.
    pub id: String,
    /// Length in seconds.
    pub seconds: f64,
    /// Measures without a model.
    pub signal: Signal,
    /// One vector per window, in the order of the track.
    pub windows: Vec<Vec<f32>>,
}

/// Hears every file of a list and adds one line per file to the output. Files already in the output
/// are skipped, so the command can continue after a stop.
pub fn run(
    files: &Path,
    windows: usize,
    runtime: &Path,
    models: &Path,
    output: &Path,
) -> Result<(), LabError> {
    let done: Vec<Heard> = if output.exists() {
        read_lines(output)?
    } else {
        Vec::new()
    };
    let done: std::collections::HashSet<String> = done.into_iter().map(|heard| heard.id).collect();
    load_runtime(runtime)?;
    let mut encoder = AudioEncoder::open(&AUDIO_MODEL.verify(models)?, THREADS)?;
    let mut writer = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(output)?;
    let (mut sound, mut decoding, mut model, mut failed) = (0.0, 0.0, 0.0, 0);
    for input in read_lines::<Input>(files)? {
        if done.contains(&input.id) {
            continue;
        }
        let start = Instant::now();
        let listening = match listen(&input.path, windows) {
            Ok(listening) => listening,
            Err(error) => {
                eprintln!("{}: {error}", input.id);
                failed += 1;
                continue;
            }
        };
        decoding += start.elapsed().as_secs_f64();
        sound += listening.seconds;
        let start = Instant::now();
        let vectors: Result<Vec<_>, _> = listening
            .windows
            .iter()
            .map(|window| encoder.encode(window))
            .collect();
        model += start.elapsed().as_secs_f64();
        let heard = Heard {
            id: input.id,
            seconds: listening.seconds,
            signal: listening.signal,
            windows: vectors?,
        };
        serde_json::to_writer(&mut writer, &heard)?;
        writer.write_all(b"\n")?;
    }
    println!(
        "{sound:.0} s of music, decoding {decoding:.1} s, model {model:.1} s, \
         {:.0} times faster than playback, {failed} files failed, most memory {} MB",
        sound / (decoding + model).max(f64::EPSILON),
        most_memory_mb()?
    );
    Ok(())
}

/// The most memory that this process used, from the Linux process table.
pub fn most_memory_mb() -> Result<u64, LabError> {
    let status = std::fs::read_to_string("/proc/self/status")?;
    let kilobytes = status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .and_then(|value| value.trim().trim_end_matches(" kB").parse::<u64>().ok())
        .ok_or("the process table has no memory value")?;
    Ok(kilobytes / 1024)
}

/// The tags that the app gives to one file, without the words of its title.
#[derive(Serialize)]
struct Described {
    id: String,
    #[serde(flatten)]
    track: TrackTags,
}

/// Writes the tags that the app hears in the files of [`run`].
pub fn describe(heard: &Path, output: &Path) -> Result<(), LabError> {
    let tracks: Vec<Described> = read_lines::<Heard>(heard)?
        .into_iter()
        .map(|heard| Described {
            track: readsonance_music::describe(&heard.windows, &heard.signal, None),
            id: heard.id,
        })
        .collect();
    write_lines(output, &tracks)
}

/// Prints how loud the app finds each file of a list, in LUFS.
pub fn print_volume(files: &Path) -> Result<(), LabError> {
    for input in read_lines::<Input>(files)? {
        println!("{}\t{:.2}", input.id, listen(&input.path, 0)?.volume);
    }
    Ok(())
}
