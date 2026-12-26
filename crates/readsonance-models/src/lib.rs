//! Runs the models of the app on the device: one for text and one for sound.
//!
//! A model file is untrusted until its hash matches the one in [`files`]. The runtime is the
//! official ONNX Runtime library, which the app loads from a path that it controls.

mod audio;
mod error;
pub mod files;
mod heads;
mod runtime;
mod spectrogram;
mod system;
mod text;

pub use audio::{AudioEncoder, SAMPLE_RATE, WINDOW_SAMPLES};
pub use error::ModelError;
pub use heads::Heads;
pub use runtime::load_runtime;
pub use system::{give_way, release_memory};
pub use text::{TextEncoder, TextKind};

/// The cosine of the angle between two vectors of length 1.
pub fn similarity(left: &[f32], right: &[f32]) -> f32 {
    left.iter().zip(right).map(|(a, b)| a * b).sum()
}

/// Scales a vector to length 1. A vector of zeros stays the same.
pub fn normalize(vector: &mut [f32]) {
    let length = similarity(vector, vector).sqrt();
    if length > 0.0 {
        for value in vector {
            *value /= length;
        }
    }
}
