use std::fs::File;
use std::path::Path;
use std::sync::OnceLock;

use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, TrackType};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;
use symphonia_adapter_libopus::OpusDecoder;
use thiserror::Error;

/// Longer files are refused.
pub const MAX_SECONDS: f64 = 4.0 * 3600.0;
/// A file with more damaged parts than this is refused.
const MAX_DAMAGED_PACKETS: usize = 200;
const MAX_CHANNELS: usize = 32;
const RATES: std::ops::RangeInclusive<u32> = 8_000..=384_000;

/// A file cannot be used as music.
#[derive(Debug, Error)]
pub enum SoundError {
    /// The file cannot be opened.
    #[error("the file cannot be opened: {0}")]
    Io(#[from] std::io::Error),
    /// The format or the codec is not supported, or the file is damaged.
    #[error("the sound cannot be decoded: {0}")]
    Decode(#[from] Error),
    /// The file has no sound.
    #[error("the file has no sound")]
    Empty,
    /// The file goes over a limit.
    #[error("the file goes over a limit: {0}")]
    Limit(&'static str),
}

/// An open music file that gives its sound in small blocks.
pub struct SoundFile {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track: u32,
    rate: u32,
    seconds: Option<f64>,
    decoded: usize,
    damaged: usize,
    interleaved: Vec<f32>,
    mono: Vec<f32>,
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

impl SoundFile {
    /// Opens a file and finds its main sound.
    ///
    /// # Errors
    ///
    /// The format or the codec is not supported, or the file goes over a limit.
    pub fn open(path: &Path) -> Result<Self, SoundError> {
        let source = MediaSourceStream::new(
            Box::new(File::open(path)?),
            MediaSourceStreamOptions::default(),
        );
        let mut hint = Hint::new();
        if let Some(extension) = path.extension().and_then(|extension| extension.to_str()) {
            hint.with_extension(extension);
        }
        let format = symphonia::default::get_probe().probe(
            &hint,
            source,
            FormatOptions::default(),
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
        let rate = parameters
            .sample_rate
            .ok_or(SoundError::Limit("no sample rate"))?;
        if !RATES.contains(&rate) {
            return Err(SoundError::Limit("sample rate"));
        }
        let decoder = codecs().make_audio_decoder(parameters, &AudioDecoderOptions::default())?;
        let seconds = track
            .num_frames
            .map(|frames| frames as f64 / f64::from(rate))
            .filter(|seconds| *seconds > 0.0);
        if seconds.is_some_and(|seconds| seconds > MAX_SECONDS) {
            return Err(SoundError::Limit("duration"));
        }
        Ok(Self {
            track: track.id,
            rate,
            seconds,
            decoder,
            format,
            decoded: 0,
            damaged: 0,
            interleaved: Vec::new(),
            mono: Vec::new(),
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

    /// Decodes the whole file to know its length.
    pub(super) fn count_seconds(mut self) -> Result<f64, SoundError> {
        while self.next_block()?.is_some() {}
        Ok(self.decoded as f64 / f64::from(self.rate))
    }

    /// The next block of mono sound, or nothing at the end. Damaged parts are skipped.
    ///
    /// # Errors
    ///
    /// The file changes its format, is too long, or has too many damaged parts.
    pub fn next_block(&mut self) -> Result<Option<&[f32]>, SoundError> {
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) => return Ok(None),
                // A file that was cut is still useful until that point.
                Err(Error::IoError(error))
                    if error.kind() == std::io::ErrorKind::UnexpectedEof && self.decoded > 0 =>
                {
                    return Ok(None);
                }
                Err(error) => return Err(error.into()),
            };
            if packet.track_id != self.track {
                continue;
            }
            let buffer = match self.decoder.decode(&packet) {
                Ok(buffer) => buffer,
                Err(Error::DecodeError(_) | Error::IoError(_))
                    if self.damaged < MAX_DAMAGED_PACKETS =>
                {
                    self.damaged += 1;
                    continue;
                }
                Err(error) => return Err(error.into()),
            };
            if buffer.is_empty() {
                continue;
            }
            if buffer.spec().rate() != self.rate {
                return Err(SoundError::Limit("the sample rate changes"));
            }
            let channels = buffer.num_planes();
            if channels == 0 || channels > MAX_CHANNELS {
                return Err(SoundError::Limit("channels"));
            }
            buffer.copy_to_vec_interleaved(&mut self.interleaved);
            self.mono.clear();
            self.mono
                .extend(self.interleaved.chunks_exact(channels).map(|frame| {
                    let sum: f32 = frame.iter().sum();
                    // A damaged file can hold numbers that are not sound.
                    if sum.is_finite() {
                        (sum / channels as f32).clamp(-1.0, 1.0)
                    } else {
                        0.0
                    }
                }));
            self.decoded += self.mono.len();
            if self.decoded as f64 > MAX_SECONDS * f64::from(self.rate) {
                return Err(SoundError::Limit("duration"));
            }
            return Ok(Some(&self.mono));
        }
    }
}
