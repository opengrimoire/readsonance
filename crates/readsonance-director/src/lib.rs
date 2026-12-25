//! Matches scenes with tracks and decides what plays.
//!
//! [`Director`] is a pure state machine. The time, the reading and the players come in as events,
//! and commands for the players go out.

mod choice;
mod config;
mod cues;
mod director;
mod fit;
mod reading;
#[cfg(any(test, feature = "simulate"))]
pub mod simulate;
mod track;

pub use choice::Reason;
pub use config::Config;
pub use director::{
    BookPlan, Change, Command, Director, Event, NowPlaying, Plan, PlannedScene, PlannedTrack,
    PlayId, ScenePlan, Signal, Silence, Sound, Status, Trouble,
};
pub use fit::{Aspect, Fit, Level, Weights, fit};

pub use track::{Choices, FileId, Source, SourceKind, Track};
