//! How loud things play.

use std::f32::consts::FRAC_PI_2;

use crate::engine::Frame;

/// The loudness of every track, in LUFS. It is the target of EBU R 128, which leaves room for the
/// loudest moments of nearly all music.
const TARGET_LUFS: f32 = -23.0;
/// The loudness of usual music, for a track that the analysis has not heard.
const USUAL_LUFS: f32 = -15.0;
/// A quiet track does not become louder than this, in decibels. More would raise its noise.
const MAX_GAIN_DB: f32 = 9.0;
/// Below this level the sound stays as it is. Above it, the limiter makes the peaks round.
const KNEE: f32 = 0.8;

/// The factor that gives a track the common loudness. `volume` is its own loudness in LUFS.
pub fn gain_for(volume: Option<f32>) -> f32 {
    let gain = (TARGET_LUFS - volume.unwrap_or(USUAL_LUFS)).min(MAX_GAIN_DB);
    10.0_f32.powf(gain / 20.0)
}

/// Keeps the sum of the tracks below the maximum, without a hard edge.
pub(crate) fn limit(frame: Frame) -> Frame {
    frame.map(|sample| {
        let level = sample.abs();
        if level <= KNEE {
            sample
        } else {
            let room = 1.0 - KNEE;
            (KNEE + room * ((level - KNEE) / room).tanh()).copysign(sample)
        }
    })
}

/// A level that moves from 0 to 1 and back without a jump.
///
/// It moves on a quarter of a circle. So while one track leaves and another one comes, their power
/// together stays the same.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ramp {
    angle: f32,
    target: f32,
    step: f32,
}

impl Ramp {
    pub(crate) fn at(level: f32) -> Self {
        let angle = level.clamp(0.0, 1.0).asin();
        Self {
            angle,
            target: angle,
            step: 0.0,
        }
    }

    /// Moves to a level from where it is now.
    pub(crate) fn move_to(&mut self, level: f32, frames: usize) {
        self.target = level.clamp(0.0, 1.0).asin();
        self.step = (self.target - self.angle).abs() / frames.max(1) as f32;
    }

    /// Becomes silent in this many frames, or sooner if it was already faster.
    pub(crate) fn leave(&mut self, frames: usize) {
        let step = self.angle / frames.max(1) as f32;
        self.step = if self.target <= 0.0 {
            self.step.max(step)
        } else {
            step
        };
        self.target = 0.0;
    }

    pub(crate) fn next(&mut self) -> f32 {
        if self.angle < self.target {
            self.angle = (self.angle + self.step).min(self.target);
        } else if self.angle > self.target {
            self.angle = (self.angle - self.step).max(self.target);
        }
        if self.angle >= FRAC_PI_2 {
            1.0
        } else {
            self.angle.sin()
        }
    }

    /// Whether it is silent and stays silent.
    pub(crate) fn is_closed(&self) -> bool {
        self.angle <= 0.0 && self.target <= 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracks_get_the_same_loudness() {
        assert!((gain_for(Some(-23.0)) - 1.0).abs() < 1e-6);
        assert!((gain_for(Some(-17.0)) - 0.501).abs() < 0.001);
        assert_eq!(gain_for(None), gain_for(Some(USUAL_LUFS)));
        // A very quiet track stays a little quieter.
        assert_eq!(gain_for(Some(-50.0)), gain_for(Some(-32.0)));
    }

    #[test]
    fn the_limiter_never_reaches_the_maximum_and_never_jumps() {
        let mut before = limit([-4.0; 2])[0];
        for index in -4_000..=4_000 {
            let sample = index as f32 / 1_000.0;
            let limited = limit([sample; 2])[0];
            assert!(limited.abs() <= 1.0);
            assert!((-1e-6..=0.0011).contains(&(limited - before)), "{sample}");
            if sample.abs() <= KNEE {
                assert_eq!(limited, sample);
            }
            before = limited;
        }
    }

    #[test]
    fn two_ramps_keep_the_power() {
        let (mut old, mut new) = (Ramp::at(1.0), Ramp::at(0.0));
        old.move_to(0.0, 1_000);
        new.move_to(1.0, 1_000);
        for _ in 0..1_000 {
            let power = old.next().powi(2) + new.next().powi(2);
            assert!((power - 1.0).abs() < 1e-3, "{power}");
        }
        assert!(old.next() < 1e-3 && new.next() > 0.999);
    }
}
