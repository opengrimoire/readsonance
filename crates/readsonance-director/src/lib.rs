//! Matches scenes with tracks and decides what plays.
//!
//! [`Director`] is a pure state machine. The time, the reading and the players come in as events,
//! and commands for the players go out.

mod choice;
mod config;
mod director;
mod fit;
mod reading;
#[cfg(any(test, feature = "simulate"))]
pub mod simulate;
mod track;

pub use choice::Reason;
pub use config::Config;
pub use director::{
    Change, Command, Director, Event, NowPlaying, PlayId, Signal, Silence, Sound, Status, Trouble,
};
pub use fit::{Aspect, Fit, Weights, fit};
pub use track::{Choices, FileId, Source, SourceKind, Style, Track};
