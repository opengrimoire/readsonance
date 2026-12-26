use std::ffi::c_void;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

use ndk::audio::{
    AudioCallbackResult, AudioContentType, AudioError, AudioFormat, AudioStream,
    AudioStreamBuilder, AudioUsage,
};

use crate::output::{Device, Lost, Output, OutputError, Tap};

/// The system mixes the two channels for a device that has another number of them.
const CHANNELS: usize = 2;

/// The output that the person chose in the system.
///
/// It uses the audio interface of the system directly. The one of `cpal` also calls Java when it
/// opens, and that call can panic.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemOutput;

struct SystemDevice {
    stream: AudioStream,
    rate: u32,
    /// Gives the sound to the callback of the stream, which exists before the sound does.
    taps: SyncSender<Tap>,
}

impl Output for SystemOutput {
    fn open(&mut self, lost: Lost) -> Result<Box<dyn Device>, OutputError> {
        let explain = |error: AudioError| OutputError(error.to_string());
        let (taps, received) = sync_channel(1);
        let mut sound = Sound {
            taps: received,
            tap: None,
        };
        let stream = AudioStreamBuilder::new()
            .map_err(explain)?
            .usage(AudioUsage::Media)
            .content_type(AudioContentType::Music)
            .format(AudioFormat::PCM_Float)
            .channel_count(CHANNELS as i32)
            .data_callback(Box::new(move |_, samples, frames| {
                sound.fill(samples_of(samples, frames));
                AudioCallbackResult::Continue
            }))
            // It comes only when the stream cannot be used again.
            .error_callback(Box::new(move |_, _| lost.tell()))
            .open_stream()
            .map_err(explain)?;
        let rate = u32::try_from(stream.sample_rate())
            .ok()
            .filter(|rate| *rate > 0)
            .ok_or_else(|| OutputError("it has no sample rate".to_owned()))?;
        stream.request_start().map_err(explain)?;
        Ok(Box::new(SystemDevice { stream, rate, taps }))
    }
}

impl Device for SystemDevice {
    fn rate(&self) -> u32 {
        self.rate
    }

    fn channels(&self) -> usize {
        CHANNELS
    }

    fn play(&mut self, tap: Tap) {
        // The callback lives as long as the stream, and takes the only sound at once.
        let _ = self.taps.try_send(tap);
    }
}

impl Drop for SystemDevice {
    fn drop(&mut self) {
        // The callback must be still when the stream closes. A stream that was lost is stopped.
        let _ = self.stream.request_stop();
    }
}

/// What the callback of the stream plays. It runs on a thread that must never wait.
struct Sound {
    taps: Receiver<Tap>,
    tap: Option<Tap>,
}

impl Sound {
    /// Fills the memory of the stream, with silence until there is a sound.
    fn fill(&mut self, samples: &mut [f32]) {
        if self.tap.is_none() {
            self.tap = self.taps.try_recv().ok();
        }
        for sample in samples {
            *sample = self.tap.as_mut().and_then(Iterator::next).unwrap_or(0.0);
        }
    }
}

/// The memory that the stream gives to its callback.
#[expect(unsafe_code, reason = "the system gives a plain address")]
fn samples_of<'a>(samples: *mut c_void, frames: i32) -> &'a mut [f32] {
    let count = usize::try_from(frames).unwrap_or(0) * CHANNELS;
    if samples.is_null() || count == 0 {
        return &mut [];
    }
    // SAFETY: the stream was opened with this format and number of channels, or not at all. The
    // system gives room for `frames` of them, and nothing else uses it during the callback.
    unsafe { std::slice::from_raw_parts_mut(samples.cast(), count) }
}
