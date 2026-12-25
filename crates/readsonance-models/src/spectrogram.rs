//! The picture of a sound that the audio model expects.
//!
//! It follows the feature extractor of the original model: windows of 1,024 samples each 480
//! samples, 64 bands of the Slaney scale between 50 and 14,000 Hz, and decibels.

use std::f32::consts::PI;
use std::sync::Arc;

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

use crate::audio::{SAMPLE_RATE, WINDOW_SAMPLES};

pub(crate) const BANDS: usize = 64;
pub(crate) const FRAMES: usize = WINDOW_SAMPLES / HOP + 1;
const HOP: usize = 480;
const LENGTH: usize = 1024;
const LOWEST_HZ: f64 = 50.0;
const HIGHEST_HZ: f64 = 14_000.0;
const SILENCE: f32 = 1e-10;

pub(crate) struct Spectrogram {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    /// First bin and weights of each band.
    bands: Vec<(usize, Vec<f32>)>,
}

impl Spectrogram {
    pub(crate) fn new() -> Self {
        let window = (0..LENGTH)
            .map(|index| 0.5 - 0.5 * (2.0 * PI * index as f32 / LENGTH as f32).cos())
            .collect();
        Self {
            fft: FftPlanner::new().plan_fft_forward(LENGTH),
            window,
            bands: bands(),
        }
    }

    /// Decibels of each band, frame by frame. A short sound repeats, as in the original.
    pub(crate) fn compute(&self, samples: &[f32]) -> Vec<f32> {
        let sound = fill(samples);
        let half = LENGTH / 2;
        let last = sound.len() - 1;
        let at = |position: isize| {
            // The edges are mirrored.
            let index = position.unsigned_abs();
            sound[if index > last {
                2 * last - index
            } else {
                index
            }]
        };
        let mut buffer = vec![Complex::new(0.0, 0.0); LENGTH];
        let mut power = vec![0.0; half + 1];
        let mut output = Vec::with_capacity(FRAMES * BANDS);
        for frame in 0..FRAMES {
            let start = (frame * HOP) as isize - half as isize;
            for (index, slot) in buffer.iter_mut().enumerate() {
                *slot = Complex::new(at(start + index as isize) * self.window[index], 0.0);
            }
            self.fft.process(&mut buffer);
            for (slot, value) in power.iter_mut().zip(&buffer) {
                *slot = value.norm_sqr();
            }
            output.extend(self.bands.iter().map(|(first, weights)| {
                let sum: f32 = weights
                    .iter()
                    .zip(&power[*first..])
                    .map(|(w, p)| w * p)
                    .sum();
                10.0 * sum.max(SILENCE).log10()
            }));
        }
        output
    }
}

/// Exactly one window: the start of a long sound, or whole repetitions of a short one and silence.
fn fill(samples: &[f32]) -> Vec<f32> {
    let mut sound = Vec::with_capacity(WINDOW_SAMPLES);
    if samples.len() >= WINDOW_SAMPLES {
        sound.extend_from_slice(&samples[..WINDOW_SAMPLES]);
    } else if !samples.is_empty() {
        for _ in 0..WINDOW_SAMPLES / samples.len() {
            sound.extend_from_slice(samples);
        }
    }
    sound.resize(WINDOW_SAMPLES, 0.0);
    sound
}

fn to_mel(hz: f64) -> f64 {
    if hz >= 1000.0 {
        15.0 + (hz / 1000.0).ln() * 27.0 / 6.4_f64.ln()
    } else {
        3.0 * hz / 200.0
    }
}

fn to_hz(mel: f64) -> f64 {
    if mel >= 15.0 {
        1000.0 * ((mel - 15.0) * 6.4_f64.ln() / 27.0).exp()
    } else {
        200.0 * mel / 3.0
    }
}

/// Triangles with the same area on the Slaney scale.
fn bands() -> Vec<(usize, Vec<f32>)> {
    let (low, high) = (to_mel(LOWEST_HZ), to_mel(HIGHEST_HZ));
    let edges: Vec<f64> = (0..BANDS + 2)
        .map(|index| to_hz(low + (high - low) * index as f64 / (BANDS + 1) as f64))
        .collect();
    let bin_hz = f64::from(SAMPLE_RATE) / LENGTH as f64;
    edges
        .windows(3)
        .map(|edge| {
            let (left, center, right) = (edge[0], edge[1], edge[2]);
            let first = (left / bin_hz).ceil() as usize;
            let weights = (first..=LENGTH / 2)
                .map(|bin| bin as f64 * bin_hz)
                .take_while(|hz| *hz <= right)
                .map(|hz| {
                    let height =
                        ((hz - left) / (center - left)).min((right - hz) / (right - center));
                    (height.max(0.0) * 2.0 / (right - left)) as f32
                })
                .collect();
            (first, weights)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_lights_its_band() {
        let tone: Vec<f32> = (0..WINDOW_SAMPLES)
            .map(|index| (2.0 * PI * 1000.0 * index as f32 / SAMPLE_RATE as f32).sin())
            .collect();
        let picture = Spectrogram::new().compute(&tone);
        assert_eq!(picture.len(), FRAMES * BANDS);
        let frame = &picture[500 * BANDS..501 * BANDS];
        let loudest = (0..BANDS)
            .max_by(|a, b| frame[*a].total_cmp(&frame[*b]))
            .unwrap();
        let (low, high) = (to_mel(LOWEST_HZ), to_mel(HIGHEST_HZ));
        let center = to_hz(low + (high - low) * (loudest + 1) as f64 / (BANDS + 1) as f64);
        assert!((center - 1000.0).abs() < 60.0, "{center}");
    }

    #[test]
    fn silence_and_nothing_are_quiet() {
        for sound in [vec![], vec![0.0; 100]] {
            assert!(
                Spectrogram::new()
                    .compute(&sound)
                    .iter()
                    .all(|value| *value == -100.0)
            );
        }
    }

    #[test]
    fn a_short_sound_repeats() {
        let sound = fill(&vec![1.0; 200_000]);
        assert_eq!(sound.len(), WINDOW_SAMPLES);
        assert_eq!(sound.iter().sum::<f32>(), 400_000.0);
    }
}
