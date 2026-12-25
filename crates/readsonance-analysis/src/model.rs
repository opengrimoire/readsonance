use std::future::Future;
use std::path::PathBuf;

use readsonance_models::files::{ModelFile, TEXT_MODEL, TEXT_TOKENIZER};
use readsonance_models::{ModelError, TextEncoder, load_runtime};
use readsonance_scenes::{Impression, Passage, impression};

use crate::AnalysisError;
use crate::download::{bytes_on_disk, download, secure_client};

const FILES: [ModelFile; 2] = [TEXT_TOKENIZER, TEXT_MODEL];
/// More threads than this do not make one passage much faster.
const MOST_THREADS: usize = 4;

/// Reads passages, one by one.
pub trait PassageReader {
    /// What a passage is like.
    ///
    /// # Errors
    ///
    /// The model fails.
    fn read(&mut self, passage: &Passage) -> Result<Impression, ModelError>;
}

/// The model for text: how to get it and how to open it. The tests use a fake one.
pub trait TextModel: Send + 'static {
    /// The open model.
    type Reader: PassageReader;

    /// Whether all files are on the device.
    fn is_installed(&self) -> bool;

    /// Size of all files.
    fn bytes(&self) -> u64;

    /// Gets the missing files. `progress` gets the number of bytes on the device.
    fn download(&self, progress: impl Fn(u64)) -> impl Future<Output = Result<(), AnalysisError>>;

    /// Loads the model into memory.
    ///
    /// # Errors
    ///
    /// A file is damaged, or the runtime refuses it.
    fn open(&self) -> Result<Self::Reader, ModelError>;

    /// Deletes the files, because they are damaged.
    ///
    /// # Errors
    ///
    /// A file cannot be deleted.
    fn remove(&self) -> Result<(), AnalysisError>;
}

/// The real model, in a folder of this device.
#[derive(Clone, Debug)]
pub struct InstalledModel {
    /// The ONNX Runtime library.
    pub runtime: PathBuf,
    /// Where the models are.
    pub folder: PathBuf,
}

impl PassageReader for TextEncoder {
    fn read(&mut self, passage: &Passage) -> Result<Impression, ModelError> {
        impression(passage, self)
    }
}

impl TextModel for InstalledModel {
    type Reader = TextEncoder;

    fn is_installed(&self) -> bool {
        FILES.iter().all(|file| {
            std::fs::metadata(file.in_folder(&self.folder))
                .is_ok_and(|metadata| metadata.len() == file.bytes)
        })
    }

    fn bytes(&self) -> u64 {
        FILES.iter().map(|file| file.bytes).sum()
    }

    async fn download(&self, progress: impl Fn(u64)) -> Result<(), AnalysisError> {
        let client = secure_client()?;
        for (index, file) in FILES.iter().enumerate() {
            let others: u64 = FILES
                .iter()
                .enumerate()
                .filter(|(other, _)| *other != index)
                .map(|(_, other)| bytes_on_disk(other, &self.folder))
                .sum();
            if file.verify(&self.folder).is_err() {
                download(&client, file, &self.folder, |done| progress(others + done)).await?;
            }
        }
        Ok(())
    }

    fn open(&self) -> Result<TextEncoder, ModelError> {
        load_runtime(&self.runtime)?;
        let [tokenizer, model] = [TEXT_TOKENIZER, TEXT_MODEL].map(|file| file.verify(&self.folder));
        TextEncoder::open(&model?, &tokenizer?, threads())
    }

    fn remove(&self) -> Result<(), AnalysisError> {
        for file in FILES {
            let path = file.in_folder(&self.folder);
            match std::fs::remove_file(&path) {
                Err(source) if source.kind() != std::io::ErrorKind::NotFound => {
                    return Err(AnalysisError::Io { path, source });
                }
                _ => {}
            }
        }
        Ok(())
    }
}

/// Half of the processor, so the reader stays fast.
fn threads() -> usize {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    (cores / 2).clamp(1, MOST_THREADS)
}
