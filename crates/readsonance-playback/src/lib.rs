//! Plays local music files with cross-fades and equal loudness.
//!
//! [`FilePlayer`] owns a thread that mixes the sound with an [`Engine`]. Each file has a thread
//! that decodes it, and the sound device takes the result without waiting for anybody. The engine
//! has no threads, files or clock, so a test can read every sample.

mod cast;
mod conductor;
mod engine;
mod feed;
mod join;
mod level;
mod output;
mod player;
mod pool;
mod scenes;
mod session;
mod summary;
#[cfg(not(target_os = "android"))]
mod system;
mod twins;
mod youtube;

pub use cast::{BookCharacter, BookCharacters, CharacterTrack, ThemeState};
pub use conductor::{
    BookMusic, CharacterSearch, Conductor, HeardTheme, Input, Kept, Order, SceneMusic, Start,
    TrackNames, View,
};
pub use engine::{Engine, Fed, Feed, Frame};
pub use level::gain_for;
pub use output::{Device, Lost, Output, OutputError, Tap};
pub use player::{FilePlayer, Report, Request};
pub use pool::{Pool, PoolTrack, TagsFrom};
pub use scenes::{BookScenes, SceneDetails, SceneTags, SceneTrack};
pub use session::{Reports, Session, SessionError};
pub use summary::{Part, TagsSummary};
#[cfg(not(target_os = "android"))]
pub use system::SystemOutput;
pub use twins::Twins;
pub use youtube::{FromTab, order_for_tab};
