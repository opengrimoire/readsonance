//! Listens to small sound files that are made here.

#![allow(clippy::unwrap_used, reason = "a test stops at the first surprise")]

use std::path::PathBuf;

use readsonance_music::sound::listen;

const RATE: u32 = 8_000;

/// A mono WAV file with a tone, whose header promises some seconds.
fn wav(name: &str, seconds: u32, declared: u32) -> PathBuf {
    let bytes = declared * RATE * 2;
    let mut file = Vec::new();
    file.extend(b"RIFF");
    file.extend((36 + bytes).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16_u32.to_le_bytes());
    file.extend(1_u16.to_le_bytes());
    file.extend(1_u16.to_le_bytes());
    file.extend(RATE.to_le_bytes());
    file.extend((RATE * 2).to_le_bytes());
    file.extend(2_u16.to_le_bytes());
    file.extend(16_u16.to_le_bytes());
    file.extend(b"data");
    file.extend(bytes.to_le_bytes());
    for sample in 0..seconds * RATE {
        let phase = f64::from(sample) * 440.0 * std::f64::consts::TAU / f64::from(RATE);
        file.extend(((phase.sin() * 10_000.0) as i16).to_le_bytes());
    }
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::write(&path, file).unwrap();
    path
}

#[test]
fn windows_spread_over_the_real_length() {
    for (name, declared) in [("right.wav", 40), ("longer.wav", 400)] {
        let heard = listen(&wav(name, 40, declared), 3).unwrap();
        assert!((heard.seconds - 40.0).abs() < 0.1, "{name}");
        assert_eq!(heard.windows.len(), 3, "{name}");
        assert!(
            heard
                .windows
                .iter()
                .all(|w| w.len() == heard.windows[0].len())
        );
    }
}
