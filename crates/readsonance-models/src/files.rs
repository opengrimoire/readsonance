//! The model files that the app can use, with a fixed revision, size and hash.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::ModelError;

/// One file of a model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModelFile {
    /// Path inside the folder of the models.
    pub path: &'static str,
    /// Where the app downloads it.
    pub url: &'static str,
    /// Size in bytes.
    pub bytes: u64,
    /// SHA-256 in lowercase hexadecimal.
    pub sha256: &'static str,
}

/// `intfloat/multilingual-e5-small` (MIT), converted by `Xenova/multilingual-e5-small`.
pub const TEXT_MODEL: ModelFile = ModelFile {
    path: "multilingual-e5-small/onnx/model_quantized.onnx",
    url: "https://huggingface.co/Xenova/multilingual-e5-small/resolve/761b726dd34fb83930e26aab4e9ac3899aa1fa78/onnx/model_quantized.onnx",
    bytes: 118_308_185,
    sha256: "f80102d3f2a1229f387d3c81909990d8945513e347b0eab049f7de3c6f98c193",
};

/// Splits text for [`TEXT_MODEL`].
pub const TEXT_TOKENIZER: ModelFile = ModelFile {
    path: "multilingual-e5-small/tokenizer.json",
    url: "https://huggingface.co/Xenova/multilingual-e5-small/resolve/761b726dd34fb83930e26aab4e9ac3899aa1fa78/tokenizer.json",
    bytes: 17_082_730,
    sha256: "0b44a9d7b51c3c62626640cda0e2c2f70fdacdc25bbbd68038369d14ebdf4c39",
};

/// The audio part of `laion/larger_clap_music_and_speech` (Apache 2.0), converted by
/// `Xenova/larger_clap_music_and_speech`.
pub const AUDIO_MODEL: ModelFile = ModelFile {
    path: "larger_clap_music_and_speech/onnx/audio_model_quantized.onnx",
    url: "https://huggingface.co/Xenova/larger_clap_music_and_speech/resolve/e9fd5ac1dbf3280936a7fc3ec8a020453ff184db/onnx/audio_model_quantized.onnx",
    bytes: 78_155_433,
    sha256: "021dd4fb962b4ed20cc3a6730b09e0ccf9f9c49931047032118a3b64828513a6",
};

impl ModelFile {
    /// The place of the file in a folder of models.
    pub fn in_folder(&self, folder: &Path) -> PathBuf {
        folder.join(self.path)
    }

    /// Checks the size and the hash of the file in a folder of models.
    ///
    /// # Errors
    ///
    /// The file is missing or has other content.
    pub fn verify(&self, folder: &Path) -> Result<PathBuf, ModelError> {
        let path = self.in_folder(folder);
        self.verify_at(&path)?;
        Ok(path)
    }

    /// Checks the size and the hash of the file at any place, such as an unfinished download.
    ///
    /// # Errors
    ///
    /// The file is missing or has other content.
    pub fn verify_at(&self, path: &Path) -> Result<(), ModelError> {
        let io = |source| ModelError::Io {
            path: path.to_owned(),
            source,
        };
        let mut file = File::open(path).map_err(io)?;
        if file.metadata().map_err(io)?.len() != self.bytes {
            return Err(ModelError::Hash {
                path: path.to_owned(),
            });
        }
        let mut hash = Sha256::new();
        let mut buffer = vec![0; 1 << 20];
        loop {
            let count = file.read(&mut buffer).map_err(io)?;
            if count == 0 {
                break;
            }
            hash.update(&buffer[..count]);
        }
        let digest: String = hash
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        if digest == self.sha256 {
            Ok(())
        } else {
            Err(ModelError::Hash {
                path: path.to_owned(),
            })
        }
    }
}
