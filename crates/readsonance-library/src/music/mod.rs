//! The music of this device: the folders of the person, their files and the tracks in them.
//!
//! A file is a place, and a track is a recording. Two files with the same sound, or with the same
//! texts and length, are one track.

mod away;
mod corrections;
mod folders;
mod hearing;
mod identity;
mod others;
mod plan;
mod scan;
mod tracks;
mod videos;

use std::sync::atomic::{AtomicU64, Ordering};

use tokio::sync::{Mutex, MutexGuard};

pub use corrections::{Correction, TagGroup, TrackChoices};
pub(crate) use corrections::{checked, describe};
pub use folders::MusicFolder;
pub use hearing::UnheardFile;
pub use scan::{Scan, ScanProgress};
pub use tracks::{FailedFile, HeardTrack, LocalTrack, MusicCount};
pub use videos::{OwnVideo, Twin};

/// Lets one scan or one change of the folders run at a time.
#[derive(Debug, Default)]
pub(crate) struct MusicGate {
    turn: Mutex<()>,
    /// Grows when the folders change, so a scan of the old folders stops early.
    folders: AtomicU64,
}

impl MusicGate {
    /// Waits for the turn of a scan. The number says which folders it is about.
    async fn scan(&self) -> (MutexGuard<'_, ()>, u64) {
        let turn = self.turn.lock().await;
        (turn, self.folders.load(Ordering::Acquire))
    }

    fn is_current(&self, folders: u64) -> bool {
        self.folders.load(Ordering::Acquire) == folders
    }

    /// Stops a running scan and takes its turn.
    async fn change(&self) -> MutexGuard<'_, ()> {
        self.folders.fetch_add(1, Ordering::AcqRel);
        self.turn.lock().await
    }
}
