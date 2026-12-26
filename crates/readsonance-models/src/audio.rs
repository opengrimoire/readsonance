use std::path::Path;

use ort::session::Session;
use ort::value::TensorRef;

use crate::runtime::open;
use crate::spectrogram::{BANDS, FRAMES, Spectrogram};
use crate::{ModelError, normalize};

/// Samples per second that the audio model expects.
pub const SAMPLE_RATE: u32 = 48_000;
/// Samples that the audio model hears at once: 10 seconds.
pub const WINDOW_SAMPLES: usize = 480_000;

/// Turns 10 seconds of sound into a vector that can be compared with descriptions.
pub struct AudioEncoder {
    session: Session,
    spectrogram: Spectrogram,
}

impl AudioEncoder {
    /// Opens the model. Load the runtime first.
    ///
    /// # Errors
    ///
    /// The runtime refuses the file.
    pub fn open(model: &Path, threads: usize) -> Result<Self, ModelError> {
        Ok(Self {
            session: open(model, threads)?,
            spectrogram: Spectrogram::new(),
        })
    }

    /// The vector of one window of mono sound at [`SAMPLE_RATE`]. Its length is 1.
    ///
    /// # Errors
    ///
    /// The model fails.
    pub fn encode(&mut self, samples: &[f32]) -> Result<Vec<f32>, ModelError> {
        let picture = self.spectrogram.compute(samples);
        let input = TensorRef::from_array_view(([1, 1, FRAMES, BANDS], picture.as_slice()))?;
        let output = self.session.run(ort::inputs!["input_features" => input])?;
        let (_, vector) = output
            .get("audio_embeds")
            .ok_or(ModelError::Output)?
            .try_extract_tensor::<f32>()?;
        let mut vector = vector.to_vec();
        normalize(&mut vector);
        Ok(vector)
    }
}
