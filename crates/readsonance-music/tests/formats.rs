//! Opens a tone in every format that the app promises, and files that are damaged or hostile.
//!
//! The left channel of each file in `fixtures/sounds` has a tone of 440 Hz and the right one a tone
//! of 660 Hz, so the test knows the right sound without another decoder.

#![allow(clippy::unwrap_used, reason = "a test stops at the first surprise")]

use std::f64::consts::TAU;
use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use readsonance_music::sound::{Fingerprint, Fingerprinting, SoundError, SoundFile, listen};

const FORMATS: [&str; 12] = [
    "aac.m4a",
    "adts.aac",
    "alac.m4a",
    "flac.flac",
    "mp3.mp3",
    "opus.opus",
    "opus.webm",
    "pcm.aiff",
    "pcm.wav",
    "video.mp4",
    "vorbis.mka",
    "vorbis.ogg",
];
const SECONDS: f64 = 3.0;
const LEVEL: f64 = 0.3;

fn sounds() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/sounds")
}

fn made(name: &str, bytes: &[u8]) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

/// The two channels of a file and its rate.
fn decode(file: &mut SoundFile) -> [Vec<f32>; 2] {
    let mut channels = [Vec::new(), Vec::new()];
    while let Some(block) = file.next_block().unwrap() {
        assert_eq!(block.channels, 2);
        for frame in block.samples.as_chunks::<2>().0 {
            channels[0].push(frame[0]);
            channels[1].push(frame[1]);
        }
    }
    channels
}

/// How loud one tone is in a sound.
fn level(sound: &[f32], rate: u32, hz: f64) -> f64 {
    let (mut sine, mut cosine) = (0.0, 0.0);
    for (index, sample) in sound.iter().enumerate() {
        let phase = TAU * hz * index as f64 / f64::from(rate);
        sine += f64::from(*sample) * phase.sin();
        cosine += f64::from(*sample) * phase.cos();
    }
    2.0 * sine.hypot(cosine) / sound.len() as f64
}

fn fingerprint(path: &Path) -> Fingerprint {
    let mut file = Fingerprinting::open(path).unwrap();
    loop {
        if let Some(fingerprint) = file.step().unwrap() {
            return fingerprint;
        }
    }
}

#[test]
fn every_format_gives_the_same_sound() {
    for name in FORMATS {
        let mut file = SoundFile::open(&sounds().join(name)).unwrap();
        let rate = file.rate();
        let channels = decode(&mut file);
        let seconds = channels[0].len() as f64 / f64::from(rate);
        // A file without a container cannot say that its last part is not full.
        let extra = if name == "adts.aac" { 0.1 } else { 0.06 };
        assert!((seconds - SECONDS).abs() < extra, "{name}: {seconds} s");
        for (sound, [right, wrong]) in channels.iter().zip([[440.0, 660.0], [660.0, 440.0]]) {
            let middle = &sound[sound.len() / 4..sound.len() * 3 / 4];
            let found = level(middle, rate, right);
            assert!((found - LEVEL).abs() < 0.02, "{name}: {found}");
            assert!(level(middle, rate, wrong) < 0.02, "{name}");
        }
    }
}

#[test]
fn the_labels_of_a_file_are_clean() {
    // The decoder does not give the labels of a WAV file, and this AAC file has none.
    let without = ["adts.aac", "pcm.wav"];
    for name in FORMATS.into_iter().filter(|name| !without.contains(name)) {
        let labels = SoundFile::open(&sounds().join(name)).unwrap().labels();
        let text = |label: &Option<readsonance_music::catalog::Name>| {
            label.as_ref().map(|label| label.as_str().to_owned())
        };
        // Matroska keeps the title outside of its tags, and the decoder does not give it.
        let title = (!name.ends_with(".webm") && !name.ends_with(".mka")).then_some("A tone");
        assert_eq!(text(&labels.title).as_deref(), title, "{name}");
        assert_eq!(text(&labels.artist).as_deref(), Some("Somebody"), "{name}");
        assert_eq!(
            text(&labels.album).as_deref(),
            Some("Test sounds"),
            "{name}"
        );
        assert_eq!(text(&labels.genre).as_deref(), Some("Ambient"), "{name}");
        assert_eq!(labels.number, Some(3), "{name}");
        assert!(!labels.lyrics, "{name}");
    }
}

#[test]
fn a_file_can_start_later() {
    for name in FORMATS {
        let mut file = SoundFile::open(&sounds().join(name)).unwrap();
        file.seek(2.0).unwrap();
        let rate = file.rate();
        let channels = decode(&mut file);
        let left = channels[0].len() as f64 / f64::from(rate);
        assert!((0.9..1.6).contains(&left), "{name}: {left} s are left");
    }
}

#[test]
fn a_fingerprint_knows_the_length_and_ignores_the_labels() {
    for name in FORMATS {
        let path = sounds().join(name);
        let seconds = fingerprint(&path).seconds.unwrap();
        assert!((seconds - SECONDS).abs() < 0.1, "{name}: {seconds} s");
        let decoded = listen(&path, 1).unwrap().seconds;
        assert!(
            (seconds - decoded).abs() < 0.02,
            "{name}: {seconds} s and {decoded} s"
        );
    }
    let original = std::fs::read(sounds().join("flac.flac")).unwrap();
    let place = original
        .windows(8)
        .position(|part| part == b"Somebody")
        .unwrap();
    let mut other = original.clone();
    other[place..place + 8].copy_from_slice(b"Everyone");
    let one = fingerprint(&sounds().join("flac.flac"));
    assert_eq!(fingerprint(&made("labels.flac", &other)), one);
    let last = other.len() - 100;
    other[last] ^= 1;
    assert_ne!(fingerprint(&made("sound.flac", &other)).sound, one.sound);
}

#[test]
fn a_cut_file_plays_until_the_cut() {
    for name in ["mp3.mp3", "flac.flac", "vorbis.ogg", "opus.opus", "pcm.wav"] {
        let original = std::fs::read(sounds().join(name)).unwrap();
        let cut = made(&format!("cut-{name}"), &original[..original.len() * 6 / 10]);
        let heard = listen(&cut, 3).unwrap();
        assert!(
            (0.9..2.4).contains(&heard.seconds),
            "{name}: {}",
            heard.seconds
        );
        assert_eq!(heard.windows.len(), 1);
    }
}

#[test]
fn a_file_without_a_length_plays_to_its_end() {
    // Noise and then a calm tone, with a variable bit rate and nothing that says the length. A guess
    // from the first parts is much too short.
    let path = sounds().join("variable.mp3");
    let heard = listen(&path, 1).unwrap().seconds;
    assert!((SECONDS..SECONDS + 0.1).contains(&heard), "{heard}");
}

#[test]
fn a_damaged_part_does_not_move_the_sound_after_it() {
    let mut bytes = std::fs::read(sounds().join("variable.mp3")).unwrap();
    let whole = listen(&sounds().join("variable.mp3"), 1).unwrap().seconds;
    let headers: Vec<usize> = bytes
        .windows(2)
        .enumerate()
        .filter(|(_, pair)| *pair == [0xff, 0xfb])
        .map(|(index, _)| index)
        .collect();
    // The values after the header of one part are not possible.
    let part = headers[headers.len() / 2] + 4;
    bytes[part..part + 32].fill(0xff);
    let heard = listen(&made("one-damaged.mp3", &bytes), 1).unwrap().seconds;
    assert!((heard - whole).abs() < 0.001, "{heard} and {whole}");
}

#[test]
fn a_damaged_file_never_stops_the_app() {
    for name in FORMATS {
        let original = std::fs::read(sounds().join(name)).unwrap();
        for step in [7, 97, 1009] {
            let mut damaged = original.clone();
            for index in (step..damaged.len()).step_by(step) {
                damaged[index] = damaged[index].wrapping_mul(31).wrapping_add(17);
            }
            let path = made(&format!("damaged-{step}-{name}"), &damaged);
            if let Ok(heard) = listen(&path, 1) {
                assert!(heard.signal.loudness.is_finite());
                assert!(
                    heard
                        .windows
                        .iter()
                        .flatten()
                        .all(|sample| sample.is_finite())
                );
            }
        }
        for length in [0, 3, 40, 300] {
            let path = made(&format!("short-{length}-{name}"), &original[..length]);
            if let Ok(heard) = listen(&path, 1) {
                assert!(heard.seconds < 0.2, "{name}: {length} bytes");
            }
        }
    }
    let text = made("text.mp3", "This is not music. ".repeat(500).as_bytes());
    assert!(listen(&text, 1).is_err());
}

#[test]
fn a_file_with_a_huge_picture_is_refused() {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("picture.mp3");
    let mut file = File::create(&path).unwrap();
    // A label of 250 MB with one picture. The file has a hole there, so it needs no space.
    let size = 250 << 20_u32;
    let in_sevens = |size: u32| [21, 14, 7, 0].map(|shift| (size >> shift) as u8 & 0x7f);
    file.write_all(b"ID3\x04\x00\x00").unwrap();
    file.write_all(&in_sevens(size)).unwrap();
    file.write_all(b"APIC").unwrap();
    file.write_all(&in_sevens(size - 10)).unwrap();
    file.write_all(b"\x00\x00\x00image/png\x00\x03\x00")
        .unwrap();
    file.seek(SeekFrom::Start(u64::from(size) + 10)).unwrap();
    file.write_all(&std::fs::read(sounds().join("mp3.mp3")).unwrap())
        .unwrap();
    drop(file);
    let refused = SoundFile::open(&path);
    std::fs::remove_file(&path).unwrap();
    assert!(matches!(refused.err(), Some(SoundError::Limit(_))));
}

#[test]
fn a_move_reaches_the_right_time() {
    // What is left until the real end says where the sound continued.
    for name in ["variable.mp3", "flac.flac", "vorbis.ogg", "opus.opus"] {
        let path = sounds().join(name);
        let mut whole = SoundFile::open(&path).unwrap();
        let mut all = Vec::new();
        while let Some(block) = whole.next_block().unwrap() {
            all.extend(block.samples.iter().step_by(block.channels).copied());
        }
        let mut file = SoundFile::open(&path).unwrap();
        let from = 1.0;
        file.seek(from).unwrap();
        let mut rest = 0;
        while let Some(block) = file.next_block().unwrap() {
            rest += block.samples.len() / block.channels;
        }
        let rate = f64::from(file.rate());
        let start = (all.len() - rest) as f64 / rate;
        assert!((start - from).abs() < 0.1, "{name}: {start} s");
    }
}
