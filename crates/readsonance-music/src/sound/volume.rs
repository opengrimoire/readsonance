use std::collections::VecDeque;
use std::f64::consts::PI;

use super::Block;

/// Loudness of a track without any sound, in LUFS. It is also the first gate of the standard.
pub const SILENCE_LUFS: f32 = -70.0;

/// Parts of the sound in each second. A block of the standard has [`PARTS`] of them.
const PARTS_PER_SECOND: u32 = 10;
const PARTS: usize = 4;
/// Quiet passages this far below the middle do not count, in decibels.
const GATE: f64 = 10.0;
/// What a channel in the middle or behind gives to each side.
const SIDE_SHARE: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// Mixes any number of channels to the left and the right one.
///
/// A sound with one channel plays on both sides. The channel for deep effects is left out.
pub fn to_stereo(block: &Block<'_>, stereo: &mut Vec<[f32; 2]>) {
    stereo.clear();
    let frames = block.samples.chunks_exact(block.channels);
    stereo.extend(frames.map(|frame| {
        let share = |index: usize| frame.get(index).copied().unwrap_or(0.0) * SIDE_SHARE;
        match frame.len() {
            1 => [frame[0]; 2],
            2 => [frame[0], frame[1]],
            3 => [frame[0] + share(2), frame[1] + share(2)],
            4 => [frame[0] + share(2), frame[1] + share(3)],
            5 => [
                frame[0] + share(2) + share(3),
                frame[1] + share(2) + share(4),
            ],
            _ => [
                frame[0] + share(2) + share(4) + share(6),
                frame[1] + share(2) + share(5) + share(7),
            ],
        }
    }));
}

/// Measures how loud a track feels, as ITU-R BS.1770 and EBU R 128 define it.
pub(super) struct VolumeMeter {
    filters: [[Filter; 2]; 2],
    part_length: usize,
    /// Energy and frames of the part that is not complete.
    part: (f64, usize),
    parts: VecDeque<f64>,
    /// Mean energy of each block.
    blocks: Vec<f64>,
}

impl VolumeMeter {
    pub(super) fn new(rate: u32) -> Self {
        let side = [Filter::head(rate), Filter::low_cut(rate)];
        Self {
            filters: [side, side],
            part_length: (rate / PARTS_PER_SECOND).max(1) as usize,
            part: (0.0, 0),
            parts: VecDeque::with_capacity(PARTS),
            blocks: Vec::new(),
        }
    }

    pub(super) fn add(&mut self, stereo: &[[f32; 2]]) {
        for frame in stereo {
            for (sample, [head, low_cut]) in frame.iter().zip(&mut self.filters) {
                let heard = low_cut.pass(head.pass(f64::from(*sample)));
                self.part.0 += heard * heard;
            }
            self.part.1 += 1;
            if self.part.1 == self.part_length {
                self.end_part();
            }
        }
    }

    fn end_part(&mut self) {
        let (energy, _) = std::mem::take(&mut self.part);
        if self.parts.len() == PARTS {
            self.parts.pop_front();
        }
        self.parts.push_back(energy);
        if self.parts.len() == PARTS {
            let length = (self.part_length * PARTS) as f64;
            self.blocks.push(self.parts.iter().sum::<f64>() / length);
        }
    }

    /// The loudness in LUFS.
    pub(super) fn finish(mut self) -> f32 {
        if self.blocks.is_empty() {
            // Shorter than one block.
            let length = self.parts.len() * self.part_length + self.part.1;
            let energy = self.parts.iter().sum::<f64>() + self.part.0;
            self.blocks.push(energy / length.max(1) as f64);
        }
        let silence = f64::from(SILENCE_LUFS);
        let Some(all) = mean_above(&self.blocks, silence) else {
            return SILENCE_LUFS;
        };
        let gate = (loudness(all) - GATE).max(silence);
        mean_above(&self.blocks, gate).map_or(SILENCE_LUFS, |mean| loudness(mean) as f32)
    }
}

fn loudness(energy: f64) -> f64 {
    -0.691 + 10.0 * energy.log10()
}

fn mean_above(blocks: &[f64], gate: f64) -> Option<f64> {
    let (sum, count) = blocks
        .iter()
        .filter(|energy| loudness(**energy) > gate)
        .fold((0.0, 0_u32), |(sum, count), energy| {
            (sum + energy, count + 1)
        });
    (count > 0).then(|| sum / f64::from(count))
}

/// A filter of the second order.
#[derive(Clone, Copy)]
struct Filter {
    input: [f64; 3],
    output: [f64; 2],
    state: [f64; 2],
}

impl Filter {
    /// Raises the high sounds, as a head does. The standard gives numbers for 48 kHz only. These
    /// values make the same filter for each rate.
    fn head(rate: u32) -> Self {
        let turn = (PI * 1_681.974_450_955_533 / f64::from(rate)).tan();
        let slope = turn / 0.707_175_236_955_419_6;
        let high = 10_f64.powf(3.999_843_853_973_347 / 20.0);
        let middle = high.powf(0.499_666_774_154_541_6);
        let whole = 1.0 + slope + turn * turn;
        Self {
            input: [
                (high + middle * slope + turn * turn) / whole,
                2.0 * (turn * turn - high) / whole,
                (high - middle * slope + turn * turn) / whole,
            ],
            output: [
                2.0 * (turn * turn - 1.0) / whole,
                (1.0 - slope + turn * turn) / whole,
            ],
            state: [0.0; 2],
        }
    }

    /// Removes the sounds that are too deep to feel loud.
    fn low_cut(rate: u32) -> Self {
        let turn = (PI * 38.135_470_876_024_44 / f64::from(rate)).tan();
        let slope = turn / 0.500_327_037_323_877_3;
        let whole = 1.0 + slope + turn * turn;
        Self {
            input: [1.0, -2.0, 1.0],
            output: [
                2.0 * (turn * turn - 1.0) / whole,
                (1.0 - slope + turn * turn) / whole,
            ],
            state: [0.0; 2],
        }
    }

    fn pass(&mut self, sample: f64) -> f64 {
        let result = self.input[0] * sample + self.state[0];
        self.state[0] = self.input[1] * sample - self.output[0] * result + self.state[1];
        self.state[1] = self.input[2] * sample - self.output[1] * result;
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATES: [u32; 4] = [22_050, 44_100, 48_000, 96_000];

    fn tone(rate: u32, seconds: u32, level: f32) -> Vec<[f32; 2]> {
        (0..rate * seconds)
            .map(|index| {
                let turn = 2.0 * PI * 997.0 * f64::from(index) / f64::from(rate);
                [turn.sin() as f32 * level; 2]
            })
            .collect()
    }

    fn measure(rate: u32, sound: &[[f32; 2]]) -> f32 {
        let mut meter = VolumeMeter::new(rate);
        for block in sound.chunks(1_000) {
            meter.add(block);
        }
        meter.finish()
    }

    #[test]
    fn a_tone_has_the_loudness_of_the_standard() {
        // EBU Tech 3341, case 1: a tone at -23 dB on both sides gives -23 LUFS.
        for rate in RATES {
            let found = measure(rate, &tone(rate, 20, 0.070_795));
            assert!((found + 23.0).abs() < 0.1, "{rate} Hz: {found}");
        }
    }

    #[test]
    fn quiet_passages_do_not_count() {
        let rate = 48_000;
        let mut sound = tone(rate, 10, 0.070_795);
        sound.extend(tone(rate, 60, 0.001));
        sound.extend(vec![[0.0; 2]; 480_000]);
        let found = measure(rate, &sound);
        assert!((found + 23.0).abs() < 0.2, "{found}");
    }

    #[test]
    fn silence_and_short_sounds_have_a_loudness() {
        assert_eq!(measure(48_000, &[]), SILENCE_LUFS);
        assert_eq!(measure(48_000, &vec![[0.0; 2]; 96_000]), SILENCE_LUFS);
        let short = &tone(48_000, 1, 0.070_795)[..12_000];
        assert!((measure(48_000, short) + 23.0).abs() < 0.5);
    }

    #[test]
    fn every_layout_becomes_two_channels() {
        let mut stereo = Vec::new();
        for channels in 1..=8 {
            let mut samples = vec![0.0; channels * 2];
            samples[0] = 0.5;
            to_stereo(
                &Block {
                    samples: &samples,
                    channels,
                },
                &mut stereo,
            );
            let right = if channels == 1 { 0.5 } else { 0.0 };
            assert_eq!(stereo, [[0.5, right], [0.0, 0.0]]);
        }
        // The deep effects of a film sound are left out.
        let samples = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0];
        to_stereo(
            &Block {
                samples: &samples,
                channels: 6,
            },
            &mut stereo,
        );
        assert_eq!(stereo, [[0.0, 0.0]]);
    }
}
