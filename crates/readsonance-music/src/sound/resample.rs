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
    let divisor = gcd(from, to);
    let (step, phases) = ((from / divisor) as usize, (to / divisor) as usize);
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

fn gcd(left: u32, right: u32) -> u32 {
    if right == 0 {
        left
    } else {
        gcd(right, left % right)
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
    fn tones_above_the_new_limit_disappear() {
        let output = resample(&tone(40_000.0, 96_000, 96_000), 96_000, 48_000);
        assert!(output[100..47_900].iter().all(|sample| sample.abs() < 0.02));
    }
}
