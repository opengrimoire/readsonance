use std::io::ErrorKind;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::OnceLock;

use symphonia::core::codecs::audio::well_known::CODEC_ID_MP3;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::packet::Packet;
use symphonia::core::units::{Time, TimeBase};
use symphonia_adapter_libopus::OpusDecoder;
use thiserror::Error;

use super::source::{Allowance, Source};
use crate::labels::Labels;

/// Longer files are refused.
pub const MAX_SECONDS: f64 = 4.0 * 3600.0;
/// A file with more damaged parts than this is refused.
const MAX_DAMAGED_PACKETS: usize = 200;
const MAX_CHANNELS: usize = 32;
/// Most silence in the place of one damaged part, in seconds. Real parts are much shorter.
const MAX_SILENCE: f64 = 1.0;
const RATES: std::ops::RangeInclusive<u32> = 8_000..=384_000;

/// A file cannot be used as music.
#[derive(Debug, Error)]
pub enum SoundError {
    /// The file cannot be opened.
    #[error("the file cannot be opened: {0}")]
    Io(#[from] std::io::Error),
    /// The app has no decoder for this format or codec.
    #[error("the format is not supported: {0}")]
    Unsupported(&'static str),
    /// The file is damaged, or it is not a sound file.
    #[error("the sound cannot be decoded: {0}")]
    Damaged(Error),
    /// The decoder stopped in the middle, because of a file that it does not expect.
    #[error("the decoder stopped")]
    Panicked,
    /// The file has no sound.
    #[error("the file has no sound")]
    Empty,
    /// The file goes over a limit.
    #[error("the file goes over a limit: {0}")]
    Limit(&'static str),
}

impl From<Error> for SoundError {
    fn from(error: Error) -> Self {
        match error {
            Error::Unsupported(what) => Self::Unsupported(what),
            Error::IoError(error) => match error.kind() {
                ErrorKind::FileTooLarge => Self::Limit("one part"),
                ErrorKind::UnexpectedEof => Self::Damaged(Error::IoError(error)),
                _ => Self::Io(error),
            },
            error => Self::Damaged(error),
        }
    }
}

/// Files come from anywhere, and an unexpected one must not stop the app.
fn guarded<T>(work: impl FnOnce() -> Result<T, SoundError>) -> Result<T, SoundError> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or(Err(SoundError::Panicked))
}

/// Some sound. The samples of the channels take turns.
#[derive(Clone, Copy, Debug)]
pub struct Block<'sound> {
    /// Samples from -1 to 1.
    pub samples: &'sound [f32],
    /// The number of channels.
    pub channels: usize,
}

/// An open music file that gives its sound in small blocks. After an error it cannot be used.
pub struct SoundFile {
    format: Box<dyn FormatReader>,
    allowance: Allowance,
    decoder: Box<dyn AudioDecoder>,
    track: u32,
    time_base: Option<TimeBase>,
    rate: u32,
    /// The lengths of the parts include silence that the encoder added and the decoder removes.
    has_added_silence: bool,
    channels: usize,
    seconds: Option<f64>,
    decoded: usize,
    damaged: usize,
    samples: Vec<f32>,
}

fn codecs() -> &'static CodecRegistry {
    static CODECS: OnceLock<CodecRegistry> = OnceLock::new();
    CODECS.get_or_init(|| {
        let mut codecs = CodecRegistry::new();
        symphonia::default::register_enabled_codecs(&mut codecs);
        codecs.register_audio_decoder::<OpusDecoder>();
        codecs
    })
}

fn in_seconds(base: TimeBase, ticks: u64) -> f64 {
    ticks as f64 * f64::from(base.numer.get()) / f64::from(base.denom.get())
}

impl SoundFile {
    /// Opens a file and finds its main sound.
    ///
    /// # Errors
    ///
    /// The format or the codec is not supported, or the file goes over a limit.
    pub fn open(path: &Path) -> Result<Self, SoundError> {
        guarded(|| Self::open_unguarded(path))
    }

    fn open_unguarded(path: &Path) -> Result<Self, SoundError> {
        let (source, allowance) = Source::open(path)?;
        let source = MediaSourceStream::new(Box::new(source), MediaSourceStreamOptions::default());
        let mut hint = Hint::new();
        if let Some(extension) = path.extension().and_then(|extension| extension.to_str()) {
            hint.with_extension(extension);
        }
        let format = symphonia::default::get_probe().probe(
            &hint,
            source,
            FormatOptions::default(),
            // The limits of these options do nothing in this version. `Source` has the real one.
            MetadataOptions::default(),
        )?;
        let track = format
            .default_track(TrackType::Audio)
            .ok_or(SoundError::Empty)?;
        let parameters = track
            .codec_params
            .as_ref()
            .and_then(|parameters| parameters.audio())
            .ok_or(SoundError::Empty)?;
        // Without a header, the length of an MP3 file is only a guess, and a cut there would lose
        // music. With one, the file also says how much silence the encoder added.
        let is_mp3 = parameters.codec == CODEC_ID_MP3;
        let is_guess = is_mp3 && track.delay.is_none();
        let options = AudioDecoderOptions::default().gapless(!is_guess);
        let decoder = codecs().make_audio_decoder(parameters, &options)?;
        let rate = parameters
            .sample_rate
            .ok_or(SoundError::Limit("no sample rate"))?;
        if !RATES.contains(&rate) {
            return Err(SoundError::Limit("sample rate"));
        }
        let channels = parameters
            .channels
            .as_ref()
            .map_or(0, |channels| channels.count())
            .min(MAX_CHANNELS);
        let media = format.media_info();
        let seconds = track
            .num_frames
            .map(|frames| frames as f64 / f64::from(rate))
            // Matroska says only the length of the whole file.
            .or_else(|| Some(in_seconds(media.time_base?, media.duration?.get())))
            .filter(|seconds| *seconds > 0.0);
        if seconds.is_some_and(|seconds| seconds > MAX_SECONDS) {
            return Err(SoundError::Limit("duration"));
        }
        Ok(Self {
            track: track.id,
            time_base: track.time_base,
            rate,
            has_added_silence: is_mp3 && !is_guess,
            channels,
            seconds,
            allowance,
            decoder,
            format,
            decoded: 0,
            damaged: 0,
            samples: Vec::new(),
        })
    }

    /// Samples per second.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// The length that the file promises. Some formats do not say it.
    pub fn seconds(&self) -> Option<f64> {
        self.seconds
    }

    /// The title, the artist and other texts of the file.
    pub fn labels(&mut self) -> Labels {
        Labels::read(&mut *self.format)
    }

    /// Moves to a time. The sound continues there or a little before.
    ///
    /// # Errors
    ///
    /// The file cannot move to this time.
    pub fn seek(&mut self, seconds: f64) -> Result<(), SoundError> {
        let time = Time::try_from_secs_f64(seconds).ok_or(SoundError::Limit("time"))?;
        self.allowance.no_limit();
        guarded(|| {
            self.format.seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time,
                    track_id: Some(self.track),
                },
            )?;
            self.decoder.reset();
            Ok(())
        })
    }

    /// The next part of the file that belongs to the sound, or nothing at the end.
    pub(super) fn next_packet(&mut self) -> Result<Option<Packet>, SoundError> {
        guarded(|| {
            loop {
                self.allowance.one_part();
                match self.format.next_packet() {
                    Ok(Some(packet)) if packet.track_id == self.track => return Ok(Some(packet)),
                    Ok(Some(_)) => {}
                    Ok(None) => return Ok(None),
                    // A file that was cut is still useful until that point, and so is the first
                    // part of a file with several.
                    Err(Error::IoError(error)) if error.kind() == ErrorKind::UnexpectedEof => {
                        return Ok(None);
                    }
                    Err(Error::ResetRequired) => return Ok(None),
                    Err(error) => return Err(error.into()),
                }
            }
        })
    }

    /// The length of a part in seconds, without the silence that an encoder added.
    pub(super) fn packet_seconds(&self, packet: &Packet) -> f64 {
        let ticks = if self.has_added_silence {
            packet
                .dur
                .saturating_sub(packet.trim_start)
                .saturating_sub(packet.trim_end)
        } else {
            packet.dur
        };
        self.time_base
            .map_or(0.0, |base| in_seconds(base, ticks.get()))
    }

    /// The next block of sound, or nothing at the end. Damaged parts are silent.
    ///
    /// # Errors
    ///
    /// The file changes its format, is too long, or has too many damaged parts.
    pub fn next_block(&mut self) -> Result<Option<Block<'_>>, SoundError> {
        loop {
            let Some(packet) = self.next_packet()? else {
                return Ok(None);
            };
            if let Some(channels) = guarded(|| self.decode(&packet))? {
                return Ok(Some(Block {
                    samples: &self.samples,
                    channels,
                }));
            }
        }
    }

    /// Decodes a part into `samples` and says how many channels it has. A damaged part of
    /// unknown length has none.
    fn decode(&mut self, packet: &Packet) -> Result<Option<usize>, SoundError> {
        let buffer = match self.decoder.decode(packet) {
            Ok(buffer) => buffer,
            Err(Error::DecodeError(_) | Error::IoError(_))
                if self.damaged < MAX_DAMAGED_PACKETS =>
            {
                self.damaged += 1;
                return Ok(self.silence(packet));
            }
            Err(error) => return Err(error.into()),
        };
        if buffer.is_empty() {
            return Ok(None);
        }
        if buffer.spec().rate() != self.rate {
            return Err(SoundError::Limit("the sample rate changes"));
        }
        let channels = buffer.num_planes();
        if channels == 0 || channels > MAX_CHANNELS {
            return Err(SoundError::Limit("channels"));
        }
        buffer.copy_to_vec_interleaved(&mut self.samples);
        for sample in &mut self.samples {
            // A damaged file can hold numbers that are not sound.
            *sample = if sample.is_finite() {
                sample.clamp(-1.0, 1.0)
            } else {
                0.0
            };
        }
        self.channels = channels;
        self.decoded += self.samples.len() / channels;
        if self.decoded as f64 > MAX_SECONDS * f64::from(self.rate) {
            return Err(SoundError::Limit("duration"));
        }
        Ok(Some(channels))
    }

    /// Puts silence in the place of a damaged part, so the sound after it keeps its time. The first
    /// part of a song that was cut from a longer file is often like this.
    fn silence(&mut self, packet: &Packet) -> Option<usize> {
        let seconds = self.packet_seconds(packet).min(MAX_SILENCE);
        let frames = (seconds * f64::from(self.rate)).round() as usize;
        self.samples.clear();
        self.samples.resize(frames * self.channels, 0.0);
        self.decoded += frames;
        (!self.samples.is_empty()).then_some(self.channels)
    }
}
