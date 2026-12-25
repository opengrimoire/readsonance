use std::path::{Path, PathBuf};

use readsonance_models::{SAMPLE_RATE, WINDOW_SAMPLES};

use super::resample::resample;
use super::signal::SignalMeter;
use super::volume::{VolumeMeter, to_stereo};
use super::{Signal, SoundError, SoundFile};

/// Length of the parts of a track that the audio model hears, in seconds.
pub const WINDOW_SECONDS: f64 = WINDOW_SAMPLES as f64 / SAMPLE_RATE as f64;
/// How much sound one step decodes, in seconds.
const STEP_SECONDS: f64 = 10.0;
/// How wrong the expected length of a file can be before the windows are placed again, in seconds.
const LENGTH_TOLERANCE: f64 = 2.0;

/// A track after a pass from start to end.
#[derive(Clone, Debug)]
pub struct Listening {
    /// Length in seconds.
    pub seconds: f64,
    /// How loud the whole track feels, in LUFS (EBU R 128).
    pub volume: f32,
    /// Measures of the whole track.
    pub signal: Signal,
    /// Mono sound at [`SAMPLE_RATE`], ready for the audio model.
    pub windows: Vec<Vec<f32>>,
}

/// Decodes a file in small steps, measures it, and keeps some windows spread over the track.
///
/// Only the windows stay in memory, so a long file needs no more memory than a short one.
pub struct Hearing {
    path: PathBuf,
    count: usize,
    expected: Option<f64>,
    pass: Pass,
}

struct Pass {
    file: SoundFile,
    meter: SignalMeter,
    volume: VolumeMeter,
    /// First sample of each window.
    starts: Vec<usize>,
    windows: Vec<Vec<f32>>,
    window_length: usize,
    position: usize,
    mono: Vec<f32>,
    stereo: Vec<[f32; 2]>,
}

impl Hearing {
    /// Opens a file to keep up to `count` windows. The expected length says where they go. A wrong
    /// or missing length costs a second pass.
    ///
    /// # Errors
    ///
    /// The app cannot use the file.
    pub fn open(path: &Path, expected: Option<f64>, count: usize) -> Result<Self, SoundError> {
        let file = SoundFile::open(path)?;
        let expected = expected.or(file.seconds());
        Ok(Self {
            path: path.to_owned(),
            count,
            expected,
            pass: Pass::new(file, &window_starts(expected.unwrap_or(0.0), count)),
        })
    }

    /// Decodes about 10 seconds of sound. The last step gives the result.
    ///
    /// # Errors
    ///
    /// The file is damaged, too long or without sound.
    pub fn step(&mut self) -> Result<Option<Listening>, SoundError> {
        if !self.pass.step()? {
            return Ok(None);
        }
        let seconds = self.pass.seconds();
        if seconds == 0.0 {
            return Err(SoundError::Empty);
        }
        if self
            .expected
            .is_some_and(|expected| (seconds - expected).abs() <= LENGTH_TOLERANCE)
        {
            return Ok(Some(self.pass.finish()));
        }
        // The windows are not spread over the real track.
        self.expected = Some(seconds);
        self.pass = Pass::new(
            SoundFile::open(&self.path)?,
            &window_starts(seconds, self.count),
        );
        Ok(None)
    }
}

impl Pass {
    fn new(file: SoundFile, starts: &[f64]) -> Self {
        let rate = f64::from(file.rate());
        Self {
            meter: SignalMeter::new(file.rate()),
            volume: VolumeMeter::new(file.rate()),
            starts: starts.iter().map(|start| (start * rate) as usize).collect(),
            windows: vec![Vec::new(); starts.len()],
            window_length: (WINDOW_SECONDS * rate).ceil() as usize,
            position: 0,
            mono: Vec::new(),
            stereo: Vec::new(),
            file,
        }
    }

    fn seconds(&self) -> f64 {
        self.position as f64 / f64::from(self.file.rate())
    }

    /// Decodes some sound and says whether the file ended.
    fn step(&mut self) -> Result<bool, SoundError> {
        let end = self.position + (STEP_SECONDS * f64::from(self.file.rate())) as usize;
        while self.position < end {
            let Some(block) = self.file.next_block()? else {
                return Ok(true);
            };
            to_stereo(&block, &mut self.stereo);
            self.volume.add(&self.stereo);
            self.mono.clear();
            self.mono.extend(
                block
                    .samples
                    .chunks_exact(block.channels)
                    .map(|frame| frame.iter().sum::<f32>() / block.channels as f32),
            );
            self.meter.add(&self.mono);
            let length = self.mono.len();
            for (window, start) in self.windows.iter_mut().zip(&self.starts) {
                let from = start.saturating_sub(self.position).min(length);
                let to = (start + self.window_length)
                    .saturating_sub(self.position)
                    .min(length);
                window.extend_from_slice(&self.mono[from..to]);
            }
            self.position += length;
        }
        Ok(false)
    }

    fn finish(&mut self) -> Listening {
        let rate = self.file.rate();
        let meter = std::mem::replace(&mut self.meter, SignalMeter::new(rate));
        let volume = std::mem::replace(&mut self.volume, VolumeMeter::new(rate));
        Listening {
            seconds: self.seconds(),
            volume: volume.finish(),
            signal: meter.finish(),
            windows: std::mem::take(&mut self.windows)
                .into_iter()
                .filter(|window| !window.is_empty())
                .map(|window| resample(&window, rate, SAMPLE_RATE))
                .collect(),
        }
    }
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
