use std::path::PathBuf;
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};
use std::thread;
use std::time::Duration;

use readsonance_music::sound::{Resampler, SoundError, SoundFile, to_stereo};

use crate::engine::{Fed, Feed};

/// Parts of sound that wait between the decoder and the engine. The engine has the long buffer.
const WAITING: usize = 16;

/// The sound of a file, which its own thread decodes. The thread ends with this value.
pub(crate) struct FileFeed {
    parts: Receiver<Fed>,
}

impl FileFeed {
    /// Starts to decode a file at a time, for an output with this rate.
    ///
    /// `on_error` learns why the file does not work.
    pub(crate) fn open(
        path: PathBuf,
        from: Duration,
        rate: u32,
        on_error: impl FnOnce(SoundError) + Send + 'static,
    ) -> Self {
        let (sender, parts) = sync_channel(WAITING);
        let decoder = thread::Builder::new().name("music-decoder".to_owned());
        let result = decoder.spawn(move || {
            let last = match decode(path, from, rate, &sender) {
                Ok(()) => Fed::End,
                Err(error) => {
                    on_error(error);
                    Fed::Failed
                }
            };
            // The engine may not want the track any more.
            let _ = sender.send(last);
        });
        // Without a thread, nobody has the sender, and the engine learns that the track failed.
        drop(result);
        Self { parts }
    }
}

impl Feed for FileFeed {
    fn next(&mut self) -> Fed {
        match self.parts.try_recv() {
            Ok(part) => part,
            Err(TryRecvError::Empty) => Fed::Late,
            Err(TryRecvError::Disconnected) => Fed::Failed,
        }
    }
}

fn decode(
    path: PathBuf,
    from: Duration,
    rate: u32,
    sender: &SyncSender<Fed>,
) -> Result<(), SoundError> {
    let mut file = SoundFile::open(&path)?;
    if !from.is_zero() {
        file.seek(from.as_secs_f64())?;
    }
    let mut resampler = Resampler::new(file.rate(), rate);
    let mut stereo = Vec::new();
    while let Some(block) = file.next_block()? {
        stereo.clear();
        to_stereo(&block, &mut stereo);
        let mut sound = Vec::new();
        resampler.add(&stereo, &mut sound);
        if !sound.is_empty() && sender.send(Fed::Sound(sound)).is_err() {
            return Ok(());
        }
    }
    let mut sound = Vec::new();
    resampler.finish(&mut sound);
    let _ = sender.send(Fed::Sound(sound));
    Ok(())
}
