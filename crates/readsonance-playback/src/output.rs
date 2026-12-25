use std::sync::mpsc::{Receiver, SyncSender, TrySendError};

use crate::player::Message;

/// Why the sound of the device does not work.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("there is no sound output: {0}")]
pub struct OutputError(pub String);

/// Opens the sound output of this device. A test has its own.
pub trait Output: Send + 'static {
    /// Opens the output that the person uses now.
    ///
    /// # Errors
    ///
    /// The device has no output, or it does not open.
    fn open(&mut self, lost: Lost) -> Result<Box<dyn Device>, OutputError>;
}

/// An open sound output. It closes when it is dropped.
pub trait Device {
    /// Samples in a second of one channel.
    fn rate(&self) -> u32;
    /// The number of channels.
    fn channels(&self) -> usize;
    /// Starts to play. The device reads one sample after another, and the first is of the left
    /// channel.
    fn play(&mut self, tap: Tap);
}

/// Tells the player that the output went away.
#[derive(Clone)]
pub struct Lost {
    pub(crate) device: u64,
    pub(crate) messages: SyncSender<Message>,
}

impl Lost {
    /// Says it. It never waits, because the device may call it from its own thread.
    pub fn tell(&self) {
        // A full queue means that the player is busy. The device tells again, or the next sound
        // does not come back.
        let _ = self.messages.try_send(Message::Lost(self.device));
    }
}

/// The samples for a device. It never waits and never ends: without sound it is silent.
pub struct Tap {
    pub(crate) device: u64,
    pub(crate) channels: usize,
    pub(crate) chunks: Receiver<Vec<f32>>,
    pub(crate) messages: SyncSender<Message>,
    pub(crate) chunk: Vec<f32>,
    pub(crate) place: usize,
    /// Silent samples until the next moment starts, so the channels never change places.
    pub(crate) silent: usize,
}

impl Tap {
    /// Gives the used memory back and takes the next sound.
    fn change_chunk(&mut self) {
        if !self.chunk.is_empty() {
            let used = Message::Used(self.device, std::mem::take(&mut self.chunk));
            if let Err(TrySendError::Full(Message::Used(_, chunk))) = self.messages.try_send(used) {
                self.chunk = chunk;
                return;
            }
        }
        if let Ok(chunk) = self.chunks.try_recv() {
            self.chunk = chunk;
            self.place = 0;
        }
    }
}

impl Iterator for Tap {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.silent > 0 {
            self.silent -= 1;
            return Some(0.0);
        }
        if self.place >= self.chunk.len() {
            self.change_chunk();
        }
        let Some(sample) = self.chunk.get(self.place) else {
            self.silent = self.channels.saturating_sub(1);
            return Some(0.0);
        };
        self.place += 1;
        Some(*sample)
    }
}
