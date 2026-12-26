use rodio::cpal::Error;
use rodio::cpal::ErrorKind;
use rodio::{ChannelCount, DeviceSinkBuilder, MixerDeviceSink, SampleRate, Source};
use std::time::Duration;

use crate::output::{Device, Lost, Output, OutputError, Tap};

/// The output that the person chose in the system.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemOutput;

struct SystemDevice(MixerDeviceSink);

impl Output for SystemOutput {
    fn open(&mut self, lost: Lost) -> Result<Box<dyn Device>, OutputError> {
        let explain = |error: rodio::DeviceSinkError| {
            let reason = std::error::Error::source(&error).map(ToString::to_string);
            OutputError(reason.unwrap_or_else(|| error.to_string()))
        };
        let on_error = move |error: Error| match error.kind() {
            // The sound goes on.
            ErrorKind::Xrun
            | ErrorKind::RealtimeDenied
            | ErrorKind::DeviceChanged
            | ErrorKind::DeviceBusy => {}
            _ => lost.tell(),
        };
        let mut sink = DeviceSinkBuilder::from_default_device()
            .map_err(explain)?
            .with_error_callback(on_error)
            .open_sink_or_fallback()
            .map_err(explain)?;
        sink.log_on_drop(false);
        Ok(Box::new(SystemDevice(sink)))
    }
}

impl Device for SystemDevice {
    fn rate(&self) -> u32 {
        self.0.config().sample_rate().get()
    }

    fn channels(&self) -> usize {
        usize::from(self.0.config().channel_count().get())
    }

    fn play(&mut self, tap: Tap) {
        let config = self.0.config();
        let sound = Sound {
            tap,
            rate: config.sample_rate(),
            channels: config.channel_count(),
        };
        self.0.mixer().add(sound);
    }
}

/// A [`Tap`] with the form that `rodio` needs. It is the form of the device, so nothing converts
/// it again.
struct Sound {
    tap: Tap,
    rate: SampleRate,
    channels: ChannelCount,
}

impl Iterator for Sound {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        self.tap.next()
    }
}

impl Source for Sound {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        self.channels
    }

    fn sample_rate(&self) -> SampleRate {
        self.rate
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}
