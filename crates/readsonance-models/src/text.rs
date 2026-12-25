use std::path::Path;

use ort::session::Session;
use ort::value::TensorRef;
use tokenizers::{EncodeOptions, Tokenizer, TruncationParams};

use crate::runtime::open;
use crate::{ModelError, normalize};

/// Pieces of a word that the text model reads at once. The rest of the text is left out.
const MAX_TOKENS: usize = 512;

/// The model learned with a different mark for each side of a comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextKind {
    /// A description to look for.
    Query,
    /// Text of a book or of a track.
    Passage,
}

/// Turns text of many languages into a vector.
pub struct TextEncoder {
    session: Session,
    tokenizer: Tokenizer,
    options: EncodeOptions,
}

impl TextEncoder {
    /// Opens the model and its tokenizer. Load the runtime first.
    ///
    /// # Errors
    ///
    /// The runtime or the tokenizer refuses its file.
    pub fn open(model: &Path, tokenizer: &Path, threads: usize) -> Result<Self, ModelError> {
        let tokenizer = tokenizers::from_file(tokenizer)
            .map_err(|error| ModelError::Tokenizer(error.to_string()))?;
        let options = EncodeOptions::default().with_truncation(TruncationParams::new(MAX_TOKENS));
        Ok(Self {
            session: open(model, threads)?,
            tokenizer,
            options,
        })
    }

    /// The vector of a text. Its length is 1.
    ///
    /// # Errors
    ///
    /// The model fails.
    pub fn encode(&mut self, text: &str, kind: TextKind) -> Result<Vec<f32>, ModelError> {
        let mark = match kind {
            TextKind::Query => "query: ",
            TextKind::Passage => "passage: ",
        };
        let failed = |error: tokenizers::Error| ModelError::Tokenizer(error.to_string());
        let encodings = self
            .tokenizer
            .encode(format!("{mark}{text}"), &self.options)
            .wait()
            .map_err(failed)?;
        let encoding = encodings.first().ok_or(ModelError::Output)?;
        let ids: Vec<i64> = encoding.ids().iter().copied().map(i64::from).collect();
        let shape = [1, ids.len()];
        let (mask, types) = (vec![1_i64; ids.len()], vec![0_i64; ids.len()]);
        let output = self.session.run(ort::inputs![
            "input_ids" => TensorRef::from_array_view((shape, ids.as_slice()))?,
            "attention_mask" => TensorRef::from_array_view((shape, mask.as_slice()))?,
            "token_type_ids" => TensorRef::from_array_view((shape, types.as_slice()))?,
        ])?;
        let (_, states) = output
            .get("last_hidden_state")
            .ok_or(ModelError::Output)?
            .try_extract_tensor::<f32>()?;
        let width = states.len().checked_div(ids.len()).unwrap_or(0);
        if width == 0 {
            return Err(ModelError::Output);
        }
        let mut mean = vec![0.0; width];
        for state in states.chunks_exact(width) {
            for (sum, value) in mean.iter_mut().zip(state) {
                *sum += value;
            }
        }
        normalize(&mut mean);
        Ok(mean)
    }
}
