//! Analyzes the open book in the background, from the place of the person to the end and then from
//! the start.
//!
//! One thread does all the work and owns all the state. The app sends it commands and watches its
//! [`Status`] and its [`Cues`]. The results stay in the library, so a book that closes in the
//! middle continues later. The text model is in memory only while there is work.

mod access;
mod download;
mod error;
mod job;
mod model;
mod queue;
#[cfg(test)]
mod testing;
mod worker;

pub use access::{Problem, Status};
pub use download::download;
pub use error::AnalysisError;
pub use model::{InstalledModel, Model, PassageReader, SoundListener};
pub use worker::{Analysis, Cues, Subject};
