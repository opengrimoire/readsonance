use std::f64::consts::PI;

/// Samples on each side that take part in one new sample.
const REACH: usize = 16;

/// Changes the sample rate with a windowed sinc filter.
///
/// The positions repeat after a few samples, so the filters are computed once.
pub(super) fn resample(samples: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || samples.is_empty() {
        return samples.to_vec();
    }
    let (step, phases) = ratio(from, to);
    // Below 1 when the new rate is lower, so high tones do not fold back.
    let cutoff = (f64::from(to) / f64::from(from)).min(1.0);
    let reach = (REACH as f64 / cutoff).ceil() as usize;
    let filters: Vec<Vec<f32>> = (0..phases)
        .map(|phase| filter(phase as f64 / phases as f64, cutoff, reach))
        .collect();
    let length = samples.len() * phases / step;
    (0..length)
        .map(|index| {
            let position = index * step;
            let (whole, phase) = (position / phases, position % phases);
            filters[phase]
                .iter()
                .enumerate()
                .filter_map(|(tap, weight)| {
                    let sample = samples.get((whole + tap + 1).checked_sub(reach)?)?;
                    Some(sample * weight)
                })
                .sum()
        })
        .collect()
}

/// Weights of the samples from `1 - reach` to `reach` around a position between two samples.
fn filter(fraction: f64, cutoff: f64, reach: usize) -> Vec<f32> {
    let weights: Vec<f64> = (0..2 * reach)
        .map(|tap| {
            let distance = tap as f64 + 1.0 - reach as f64 - fraction;
            let angle = PI * distance * cutoff;
            let sinc = if angle == 0.0 {
                1.0
            } else {
                angle.sin() / angle
            };
            let window = 0.5 + 0.5 * (PI * distance / reach as f64).cos();
            sinc * window
        })
        .collect();
    let sum: f64 = weights.iter().sum();
    weights.iter().map(|weight| (weight / sum) as f32).collect()
}

/// The most filters for one pair of rates. The usual rates need 640 at most.
const MOST_PHASES: u32 = 8192;

/// The parts of one old sample between two new ones, and the parts in one old sample.
///
/// A file can say an unusual rate, such as 44,099, that needs one filter for each sample of a
/// second. For a new rate of 48,000, its tones change by less than 0.04 %, which nobody hears.
fn ratio(from: u32, to: u32) -> (usize, usize) {
    let divisor = gcd(from, to).max(1);
    let (step, phases) = (from / divisor, to / divisor);
    if phases <= MOST_PHASES {
        return (step as usize, phases as usize);
    }
    let step = f64::from(from) * f64::from(MOST_PHASES) / f64::from(to);
    (step.round().max(1.0) as usize, MOST_PHASES as usize)
}

fn gcd(left: u32, right: u32) -> u32 {
    if right == 0 {
        left
    } else {
        gcd(right, left % right)
    }
}

/// Samples on each side for sound that a person hears. It keeps more of the highest tones.
const FINE_REACH: usize = 32;

/// Changes the sample rate of stereo sound that comes in blocks.
pub struct Resampler {
    step: usize,
    phases: usize,
    reach: usize,
    filters: Vec<Vec<f32>>,
    /// Sound that later samples still need. It starts with silence, because the first sample needs
    /// the ones before it.
    pending: Vec<[f32; 2]>,
    /// Place of the next new sample after the start of `pending`, in parts of one old sample.
    position: usize,
}

impl Resampler {
    /// Changes the rate `from` into the rate `to`.
    pub fn new(from: u32, to: u32) -> Self {
        let (step, phases) = ratio(from, to);
        let cutoff = (f64::from(to) / f64::from(from)).min(1.0);
        let (reach, filters) = if from == to {
            (0, Vec::new())
        } else {
            let reach = (FINE_REACH as f64 / cutoff).ceil() as usize;
            let filters = (0..phases)
                .map(|phase| filter(phase as f64 / phases as f64, cutoff, reach))
                .collect();
            (reach, filters)
        };
        Self {
            step,
            phases,
            reach,
            filters,
            pending: vec![[0.0; 2]; reach.saturating_sub(1)],
            position: 0,
        }
    }

    /// Adds sound, and puts the new samples that are ready at the end of `output`.
    pub fn add(&mut self, block: &[[f32; 2]], output: &mut Vec<[f32; 2]>) {
        if self.filters.is_empty() {
            output.extend_from_slice(block);
            return;
        }
        self.pending.extend_from_slice(block);
        loop {
            let start = self.position / self.phases;
            let Some(around) = self.pending.get(start..start + 2 * self.reach) else {
                break;
            };
            let weights = &self.filters[self.position % self.phases];
            let mut frame = [0.0; 2];
            for (sample, weight) in around.iter().zip(weights) {
                frame[0] += sample[0] * weight;
                frame[1] += sample[1] * weight;
            }
            output.push(frame);
            self.position += self.step;
        }
        let used = (self.position / self.phases).min(self.pending.len());
        self.pending.drain(..used);
        self.position -= used * self.phases;
    }

    /// Gives the last samples.
    pub fn finish(&mut self, output: &mut Vec<[f32; 2]>) {
        self.add(&vec![[0.0; 2]; self.reach], output);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f64, rate: u32, length: usize) -> Vec<f32> {
        (0..length)
            .map(|index| (2.0 * PI * hz * index as f64 / f64::from(rate)).sin() as f32)
            .collect()
    }

    #[test]
    fn a_tone_stays_the_same_tone() {
        for from in [22_050, 44_100, 96_000] {
            let output = resample(&tone(1000.0, from, from as usize), from, 48_000);
            let expected = tone(1000.0, 48_000, 48_000);
            assert_eq!(output.len(), 48_000);
            let worst = output[100..47_900]
                .iter()
                .zip(&expected[100..])
                .map(|(a, b)| (a - b).abs())
                .fold(0.0, f32::max);
            assert!(worst < 0.01, "{from}: {worst}");
        }
    }

    #[test]
    fn blocks_make_the_same_sound_as_the_whole() {
        for (from, to) in [
            (44_100, 48_000),
            (48_000, 44_100),
            (22_050, 48_000),
            (48_000, 48_000),
        ] {
            let left = tone(1000.0, from, from as usize);
            let right = tone(9_000.0, from, from as usize);
            let sound: Vec<[f32; 2]> = left.into_iter().zip(right).map(<[f32; 2]>::from).collect();
            let mut resampler = Resampler::new(from, to);
            let mut output = Vec::new();
            for block in sound.chunks(700) {
                resampler.add(block, &mut output);
            }
            resampler.finish(&mut output);
            assert_eq!(output.len(), to as usize, "{from} to {to}");
            let expected = [
                tone(1000.0, to, to as usize),
                tone(9_000.0, to, to as usize),
            ];
            for index in 100..to as usize - 100 {
                for side in 0..2 {
                    let error = output[index][side] - expected[side][index];
                    assert!(error.abs() < 0.001, "{from} to {to}, {index}: {error}");
                }
            }
        }
    }

    #[test]
    fn an_unusual_rate_does_not_need_more_memory() {
        for from in [8_001, 44_099, 383_999] {
            let resampler = Resampler::new(from, 48_000);
            assert_eq!(resampler.filters.len(), MOST_PHASES as usize);
            let rate = 48_000.0 * resampler.step as f64 / resampler.phases as f64;
            assert!(
                (rate / f64::from(from) - 1.0).abs() < 0.0004,
                "{from}: {rate}"
            );
        }
    }

    #[test]
    fn tones_above_the_new_limit_disappear() {
        let output = resample(&tone(40_000.0, 96_000, 96_000), 96_000, 48_000);
        assert!(output[100..47_900].iter().all(|sample| sample.abs() < 0.02));
    }
}
