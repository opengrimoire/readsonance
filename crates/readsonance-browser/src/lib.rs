//! The way from the app to one YouTube tab in the browser of the person.
//!
//! ```text
//! app <-> native host <-> extension <-> one YouTube tab
//! ```
//!
//! The browser starts the native host and passes the messages of the extension to it. The host
//! passes them to the app through a [`Link`]. The app opens an address with a [`Mark`] to start a
//! session, and the tab with that mark is the only one that it controls.

mod frame;
mod link;
mod mark;
mod message;
mod session;
mod setup;

pub use frame::{FrameError, LARGEST_FRAME, read_frame, write_frame};
pub use link::{Link, LinkError, Stream, connect};
pub use mark::Mark;
pub use message::{
    Answer, MessageError, Order, PROTOCOL, Refusal, Signal, ToApp, ToExtension, Video,
};
pub use session::{Addition, Browser, Report, Status};
pub use setup::{
    Access, BROWSERS, EXTENSION_ID, EXTENSION_ORIGIN, Found, HOST_NAME, Kind, Known, Setup,
    SetupError, System,
};
