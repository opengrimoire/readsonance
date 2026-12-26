use std::fmt;
use std::future::Future;
use std::path::PathBuf;

use readsonance_models::files::{AUDIO_MODEL, ModelFile, TEXT_MODEL, TEXT_TOKENIZER};
use readsonance_models::{AudioEncoder, ModelError, TextEncoder, load_runtime};
use readsonance_scenes::{Impression, Passage, impression};

use crate::AnalysisError;
use crate::download::{bytes_on_disk, download, secure_client};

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

/// Hears parts of a track, one by one.
pub trait SoundListener {
    /// The vector of a window of mono sound.
    ///
    /// # Errors
    ///
    /// The model fails.
    fn hear(&mut self, window: &[f32]) -> Result<Vec<f32>, ModelError>;
}

/// A model: how to get it and how to open it. The tests use a fake one.
pub trait Model: Send + 'static {
    /// The open model.
    type Open;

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
    fn open(&self) -> Result<Self::Open, ModelError>;

    /// Deletes the files, because they are damaged.
    ///
    /// # Errors
    ///
    /// A file cannot be deleted.
    fn remove(&self) -> Result<(), AnalysisError>;
}

/// A real model, in a folder of this device.
pub struct InstalledModel<Open> {
    runtime: PathBuf,
    folder: PathBuf,
    files: &'static [ModelFile],
    /// Opens the verified files, in the order of `files`.
    load: fn(&[PathBuf]) -> Result<Open, ModelError>,
}

impl InstalledModel<TextEncoder> {
    /// The model that reads books. `runtime` is the ONNX Runtime library, and `folder` is where
    /// the models are.
    pub fn text(runtime: PathBuf, folder: PathBuf) -> Self {
        Self {
            runtime,
            folder,
            files: &[TEXT_TOKENIZER, TEXT_MODEL],
            load: |files| match files {
                [tokenizer, model] => TextEncoder::open(model, tokenizer, threads()),
                _ => Err(ModelError::Output),
            },
        }
    }
}

impl InstalledModel<AudioEncoder> {
    /// The model that hears music. `runtime` is the ONNX Runtime library, and `folder` is where
    /// the models are.
    pub fn audio(runtime: PathBuf, folder: PathBuf) -> Self {
        Self {
            runtime,
            folder,
            files: &[AUDIO_MODEL],
            load: |files| match files {
                [model] => AudioEncoder::open(model, threads()),
                _ => Err(ModelError::Output),
            },
        }
    }
}

impl<Open> fmt::Debug for InstalledModel<Open> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("InstalledModel")
            .field("runtime", &self.runtime)
            .field("folder", &self.folder)
            .field("files", &self.files)
            .finish_non_exhaustive()
    }
}

impl PassageReader for TextEncoder {
    fn read(&mut self, passage: &Passage) -> Result<Impression, ModelError> {
        impression(passage, self)
    }
}

impl SoundListener for AudioEncoder {
    fn hear(&mut self, window: &[f32]) -> Result<Vec<f32>, ModelError> {
        self.encode(window)
    }
}

impl<Open: 'static> Model for InstalledModel<Open> {
    type Open = Open;

    fn is_installed(&self) -> bool {
        self.files.iter().all(|file| {
            std::fs::metadata(file.in_folder(&self.folder))
                .is_ok_and(|metadata| metadata.len() == file.bytes)
        })
    }

    fn bytes(&self) -> u64 {
        self.files.iter().map(|file| file.bytes).sum()
    }

    async fn download(&self, progress: impl Fn(u64)) -> Result<(), AnalysisError> {
        let client = secure_client()?;
        for (index, file) in self.files.iter().enumerate() {
            let others: u64 = self
                .files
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

    fn open(&self) -> Result<Open, ModelError> {
        load_runtime(&self.runtime)?;
        let files: Result<Vec<PathBuf>, ModelError> = self
            .files
            .iter()
            .map(|file| file.verify(&self.folder))
            .collect();
        (self.load)(&files?)
    }

    fn remove(&self) -> Result<(), AnalysisError> {
        for file in self.files {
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
