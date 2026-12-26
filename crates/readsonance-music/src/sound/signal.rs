use std::f32::consts::PI;
use std::sync::Arc;

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use serde::{Deserialize, Serialize};

/// Most points of the energy curve of a track.
pub const CURVE_POINTS: usize = 64;

/// The rate of most music. Its frames have [`LENGTH`] samples, and at other rates a frame has the same
/// length in time, so a file at another rate gives the same measures.
const USUAL_RATE: f32 = 44_100.0;
const LENGTH: usize = 4096;
const SILENCE_DB: f32 = -80.0;
/// The range where notes are clear, in hertz.
const NOTES_HZ: std::ops::Range<f32> = 110.0..2_000.0;
/// How well each note belongs to a major or a minor key (Krumhansl and Kessler, 1982).
const MAJOR: [f32; 12] = [
    6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88,
];
const MINOR: [f32; 12] = [
    6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17,
];

/// Measures of a whole track that do not need a model.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Signal {
    /// Usual loudness, in decibels below the maximum.
    pub loudness: f32,
    /// Decibels between the quiet and the loud parts.
    pub dynamics: f32,
    /// How fast the sound changes. Drums and fast notes give a high value.
    pub activity: f32,
    /// Center of the spectrum, in octaves above 100 Hz.
    pub brightness: f32,
    /// Above 0 when the notes fit a major key better, below 0 for a minor key.
    pub mode: f32,
    /// Energy from 0 to 1 over the track, compared with its loudest part.
    pub curve: Vec<f32>,
    /// Where the track is most intense, from 0 (start) to 1 (end).
    pub peak: f32,
}

impl Signal {
    /// Where the most intense part is, from 0 to 1, when it stands out. Then the track is on average
    /// at most half as strong as there. About half of all tracks have such a part.
    pub fn clear_peak(&self) -> Option<f32> {
        let mean = self.curve.iter().sum::<f32>() / self.curve.len().max(1) as f32;
        (mean > 0.0 && mean <= 0.5).then_some(self.peak)
    }
}

/// Measures sound block by block.
pub(super) struct SignalMeter {
    /// Samples in a frame at the rate of the sound. The next frame starts after half of them.
    length: usize,
    rate: f32,
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    pending: Vec<f32>,
    buffer: Vec<Complex<f32>>,
    before: Vec<f32>,
    notes: [f32; 12],
    frames: Vec<Frame>,
}

#[derive(Clone, Copy)]
struct Frame {
    decibels: f32,
    activity: f32,
    brightness: f32,
}

impl SignalMeter {
    pub(super) fn new(rate: u32) -> Self {
        let rate = rate as f32;
        let length = 2 * ((LENGTH / 2) as f32 * rate / USUAL_RATE).round().max(1.0) as usize;
        Self {
            length,
            rate,
            fft: FftPlanner::new().plan_fft_forward(length),
            window: (0..length)
                .map(|index| 0.5 - 0.5 * (2.0 * PI * index as f32 / length as f32).cos())
                .collect(),
            pending: Vec::new(),
            buffer: vec![Complex::new(0.0, 0.0); length],
            before: vec![0.0; LENGTH / 2],
            notes: [0.0; 12],
            frames: Vec::new(),
        }
    }

    pub(super) fn add(&mut self, block: &[f32]) {
        self.pending.extend_from_slice(block);
        let mut start = 0;
        while self.pending.len() - start >= self.length {
            self.measure(start);
            start += self.length / 2;
        }
        self.pending.drain(..start);
    }

    fn measure(&mut self, start: usize) {
        let sound = &self.pending[start..start + self.length];
        let power = sound.iter().map(|sample| sample * sample).sum::<f32>() / self.length as f32;
        for ((slot, sample), weight) in self.buffer.iter_mut().zip(sound).zip(&self.window) {
            *slot = Complex::new(sample * weight, 0.0);
        }
        self.fft.process(&mut self.buffer);
        let scale = LENGTH as f32 / self.length as f32;
        let (mut change, mut total, mut center) = (0.0, 0.0, 0.0);
        // The sounds above the range of the usual rate do not count.
        for bin in 1..(self.length / 2).min(LENGTH / 2) {
            let magnitude = self.buffer[bin].norm() * scale;
            let level = (1.0 + 10.0 * magnitude).ln();
            change += (level - self.before[bin]).max(0.0);
            self.before[bin] = level;
            let hz = bin as f32 * self.rate / self.length as f32;
            total += magnitude;
            center += magnitude * hz;
            if NOTES_HZ.contains(&hz) {
                let note = (12.0 * (hz / 440.0).log2()).round() as i32;
                self.notes[note.rem_euclid(12) as usize] += magnitude;
            }
        }
        let frames_per_second = self.rate / (self.length / 2) as f32;
        self.frames.push(Frame {
            decibels: (10.0 * power.max(1e-12).log10()).max(SILENCE_DB),
            activity: change / (LENGTH / 2) as f32 * frames_per_second,
            brightness: if total > 0.0 {
                (center / total / 100.0).max(1.0).log2()
            } else {
                0.0
            },
        });
    }

    pub(super) fn finish(mut self) -> Signal {
        if self.frames.is_empty() {
            self.pending.resize(self.length, 0.0);
            self.measure(0);
        }
        let heard: Vec<Frame> = self
            .frames
            .iter()
            .copied()
            .filter(|frame| frame.decibels > SILENCE_DB)
            .collect();
        let part = |value: fn(&Frame) -> f32, share: f32| percentile(&heard, value, share);
        let curve = self.curve();
        let loudest = (0..curve.len())
            .max_by(|left, right| curve[*left].total_cmp(&curve[*right]))
            .unwrap_or(0);
        Signal {
            loudness: part(|frame| frame.decibels, 0.5),
            dynamics: part(|frame| frame.decibels, 0.95) - part(|frame| frame.decibels, 0.1),
            activity: part(|frame| frame.activity, 0.5),
            brightness: part(|frame| frame.brightness, 0.5),
            mode: mode(&self.notes),
            peak: (loudest as f32 + 0.5) / curve.len().max(1) as f32,
            curve,
        }
    }

    /// Loudness and activity of equal parts. The highest value is 1.
    fn curve(&self) -> Vec<f32> {
        let points = self.frames.len().min(CURVE_POINTS);
        let mean = |value: fn(&Frame) -> f32, frames: &[Frame]| {
            frames.iter().map(value).sum::<f32>() / frames.len().max(1) as f32
        };
        let raw: Vec<f32> = (0..points)
            .map(|point| {
                let start = point * self.frames.len() / points;
                let end = (point + 1) * self.frames.len() / points;
                let frames = &self.frames[start..end];
                let amplitude = mean(|frame| 10.0_f32.powf(frame.decibels / 20.0), frames);
                amplitude * (1.0 + mean(|frame| frame.activity, frames)).sqrt()
            })
            .collect();
        let highest = raw.iter().copied().fold(0.0, f32::max);
        raw.iter()
            // Two decimals are enough, and they keep the stored analysis small.
            .map(|value| {
                if highest > 0.0 {
                    (value / highest * 100.0).round() / 100.0
                } else {
                    0.0
                }
            })
            .collect()
    }
}

fn percentile(frames: &[Frame], value: fn(&Frame) -> f32, share: f32) -> f32 {
    let mut values: Vec<f32> = frames.iter().map(value).collect();
    values.sort_by(f32::total_cmp);
    let index = (share * values.len().saturating_sub(1) as f32).round() as usize;
    values.get(index).copied().unwrap_or(0.0)
}

/// The best fit with a major key less the best fit with a minor key.
fn mode(notes: &[f32; 12]) -> f32 {
    let best = |profile: &[f32; 12]| {
        (0..12)
            .map(|key| fit(notes, profile, key))
            .fold(f32::NEG_INFINITY, f32::max)
    };
    best(&MAJOR) - best(&MINOR)
}

fn fit(notes: &[f32; 12], profile: &[f32; 12], key: usize) -> f32 {
    let center = |values: &[f32; 12]| values.iter().sum::<f32>() / 12.0;
    let (middle_note, middle_profile) = (center(notes), center(profile));
    let (mut both, mut left, mut right) = (0.0, 0.0, 0.0);
    for (index, note) in notes.iter().enumerate() {
        let a = note - middle_note;
        let b = profile[(index + 12 - key) % 12] - middle_profile;
        both += a * b;
        left += a * a;
        right += b * b;
    }
    if left > 0.0 {
        both / (left * right).sqrt()
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 44_100;

    fn chord(notes: &[f32], seconds: f32, volume: f32) -> Vec<f32> {
        chord_at(RATE, notes, seconds, volume)
    }

    fn chord_at(rate: u32, notes: &[f32], seconds: f32, volume: f32) -> Vec<f32> {
        (0..(seconds * rate as f32) as usize)
            .map(|index| {
                let time = index as f32 / rate as f32;
                notes
                    .iter()
                    .map(|hz| (2.0 * PI * hz * time).sin())
                    .sum::<f32>()
                    * volume
            })
            .collect()
    }

    fn measure(sound: &[f32]) -> Signal {
        measure_at(RATE, sound)
    }

    fn measure_at(rate: u32, sound: &[f32]) -> Signal {
        let mut meter = SignalMeter::new(rate);
        for block in sound.chunks(1000) {
            meter.add(block);
        }
        meter.finish()
    }

    #[test]
    fn major_and_minor_chords_differ() {
        let major = measure(&chord(&[261.63, 329.63, 392.0], 5.0, 0.1));
        let minor = measure(&chord(&[261.63, 311.13, 392.0], 5.0, 0.1));
        assert!(major.mode > 0.02, "{}", major.mode);
        assert!(minor.mode < -0.02, "{}", minor.mode);
    }

    #[test]
    fn the_peak_is_the_loud_part() {
        let mut sound = chord(&[440.0], 8.0, 0.05);
        sound.extend(chord(&[440.0], 2.0, 0.8));
        let signal = measure(&sound);
        assert!(signal.peak > 0.8, "{}", signal.peak);
        assert!(signal.dynamics > 20.0, "{}", signal.dynamics);
        assert!(signal.curve.len() <= CURVE_POINTS);
        assert!(signal.curve.iter().all(|value| (0.0..=1.0).contains(value)));
    }

    #[test]
    fn the_rate_of_a_file_does_not_change_the_measures() {
        let at = |rate: u32| {
            let sound: Vec<f32> = [[261.63, 329.63, 392.0], [220.0, 261.63, 329.63]]
                .iter()
                .cycle()
                .take(24)
                .flat_map(|notes| chord_at(rate, notes, 0.25, 0.1))
                .collect();
            measure_at(rate, &sound)
        };
        let usual = at(RATE);
        for rate in [32_000, 48_000, 96_000, 192_000] {
            let other = at(rate);
            for (name, one, two, most) in [
                ("loudness", usual.loudness, other.loudness, 0.1),
                ("dynamics", usual.dynamics, other.dynamics, 0.2),
                (
                    "activity",
                    usual.activity,
                    other.activity,
                    0.05 * usual.activity,
                ),
                ("brightness", usual.brightness, other.brightness, 0.05),
                ("mode", usual.mode, other.mode, 0.02),
            ] {
                assert!(
                    (one - two).abs() <= most,
                    "{rate} Hz, {name}: {one} and {two}"
                );
            }
        }
    }
    #[test]
    fn a_very_short_or_silent_sound_is_not_a_problem() {
        for sound in [vec![0.0; 10], vec![0.0; 100_000]] {
            let signal = measure(&sound);
            assert!(signal.loudness.is_finite() && signal.mode.is_finite());
        }
    }
}
