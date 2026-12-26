//! Connects the devices of one person on the local network, without a server.
//!
//! Two devices trust each other after the person pairs them with a code. Then they exchange what
//! the person did on each one: the [`Page`](readsonance_library::Page)s of changes and the cue
//! sheets. A book travels only when the person asks for it, and music never does.
//!
//! [`Devices`] is the one owner of this work. [`Stage`] decides on which device the music plays.

mod books;
mod connection;
mod discovery;
mod error;
mod exchange;
mod identity;
mod network;
mod pairing;
mod play;
mod service;
mod tls;
mod wire;

pub use error::{Refusal, SyncError};
pub use network::Network;
pub use pairing::{CODE_LIFE, Shown};
pub use play::{Notice, Place, Press, Read, Stage, StageView, Times, Why};
pub use service::{
    Calls, Device, Devices, Download, Event, Invitation, Options, PORT, Pairing, Trouble, View,
};
