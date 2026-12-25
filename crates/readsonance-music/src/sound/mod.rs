//! What the app hears in a local music file.

mod decode;
mod resample;
mod signal;

use std::path::Path;

use readsonance_models::{SAMPLE_RATE, WINDOW_SAMPLES};

pub use decode::{MAX_SECONDS, SoundError, SoundFile};
pub use signal::{CURVE_POINTS, Signal};

use resample::resample;
use signal::SignalMeter;

/// Length of the parts of a track that the audio model hears, in seconds.
pub const WINDOW_SECONDS: f64 = WINDOW_SAMPLES as f64 / SAMPLE_RATE as f64;

/// How wrong the declared length of a file can be before the windows are placed again, in seconds.
const LENGTH_TOLERANCE: f64 = 2.0;

/// A track after one pass from start to end.
#[derive(Clone, Debug)]
pub struct Listening {
    /// Length in seconds.
    pub seconds: f64,
    /// Measures of the whole track.
    pub signal: Signal,
    /// Mono sound at [`SAMPLE_RATE`], ready for the audio model.
    pub windows: Vec<Vec<f32>>,
}

/// Decodes a file, measures it, and keeps up to `count` windows spread over the track.
///
/// Only the windows stay in memory, so a long file needs no more memory than a short one.
/// A file that is wrong about its length is decoded twice.
///
/// # Errors
///
/// The file is not music that the app can decode, or it is damaged or too long.
pub fn listen(path: &Path, count: usize) -> Result<Listening, SoundError> {
    let mut file = SoundFile::open(path)?;
    let declared = match file.seconds() {
        Some(seconds) => seconds,
        None => SoundFile::open(path)?.count_seconds()?,
    };
    let first = hear(&mut file, &window_starts(declared, count))?;
    if (first.seconds - declared).abs() <= LENGTH_TOLERANCE {
        return Ok(first);
    }
    // The file is wrong about its length, so the windows are not spread over the real track.
    hear(
        &mut SoundFile::open(path)?,
        &window_starts(first.seconds, count),
    )
}

/// Decodes a file from start to end and keeps the windows that start at some seconds.
fn hear(file: &mut SoundFile, starts: &[f64]) -> Result<Listening, SoundError> {
    let rate = file.rate();
    let starts: Vec<usize> = starts
        .iter()
        .map(|start| (start * f64::from(rate)) as usize)
        .collect();
    let length = (WINDOW_SECONDS * f64::from(rate)).ceil() as usize;
    let mut windows = vec![Vec::new(); starts.len()];
    let mut meter = SignalMeter::new(rate);
    let mut position = 0;
    while let Some(block) = file.next_block()? {
        meter.add(block);
        for (window, start) in windows.iter_mut().zip(&starts) {
            let from = start.saturating_sub(position).min(block.len());
            let to = (start + length).saturating_sub(position).min(block.len());
            window.extend_from_slice(&block[from..to]);
        }
        position += block.len();
    }
    if position == 0 {
        return Err(SoundError::Empty);
    }
    Ok(Listening {
        seconds: position as f64 / f64::from(rate),
        signal: meter.finish(),
        windows: windows
            .into_iter()
            .filter(|window| !window.is_empty())
            .map(|window| resample(&window, rate, SAMPLE_RATE))
            .collect(),
    })
}

/// Starts of `count` windows in the middle of equal parts. A short track has fewer windows.
fn window_starts(seconds: f64, count: usize) -> Vec<f64> {
    let fitting = (seconds / WINDOW_SECONDS).floor().max(1.0) as usize;
    let count = count.min(fitting);
    (0..count)
        .map(|index| {
            let center = seconds * (index as f64 + 0.5) / count as f64;
            (center - WINDOW_SECONDS / 2.0).clamp(0.0, (seconds - WINDOW_SECONDS).max(0.0))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_spread_over_the_track() {
        assert_eq!(window_starts(100.0, 1), [45.0]);
        assert_eq!(window_starts(100.0, 2), [20.0, 70.0]);
        assert_eq!(window_starts(25.0, 5), [1.25, 13.75]);
        assert_eq!(window_starts(4.0, 3), [0.0]);
    }
}
