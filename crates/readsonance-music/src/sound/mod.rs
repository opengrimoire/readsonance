//! What the app hears in a local music file.

mod decode;
mod fingerprint;
mod hearing;
mod resample;
mod signal;
mod source;
mod volume;

use std::path::Path;

pub use decode::{Block, MAX_SECONDS, SoundError, SoundFile};
pub use fingerprint::{Fingerprint, Fingerprinting, SoundId};
pub use hearing::{Hearing, Listening, WINDOW_SECONDS};
pub use resample::Resampler;
pub use signal::{CURVE_POINTS, Signal};
pub use volume::{SILENCE_LUFS, to_stereo};

/// Decodes a file, measures it, and keeps up to `count` windows spread over the track.
///
/// # Errors
///
/// The file is not music that the app can decode, or it is damaged or too long.
pub fn listen(path: &Path, count: usize) -> Result<Listening, SoundError> {
    let mut packets = Fingerprinting::open(path)?;
    let seconds = loop {
        if let Some(fingerprint) = packets.step()? {
            break fingerprint.seconds;
        }
    };
    let mut hearing = Hearing::open(path, seconds, count)?;
    loop {
        if let Some(listening) = hearing.step()? {
            return Ok(listening);
        }
    }
}
