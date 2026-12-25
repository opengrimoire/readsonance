use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{SoundError, SoundFile};
use crate::catalog::checked_text;

/// How much of a file one step reads.
const STEP_BYTES: usize = 8 << 20;

checked_text! {
    /// The SHA-256 of the sound of a file as it is stored. Other titles or another name of the file
    /// do not change it.
    SoundId, "sound ID", |text| {
        text.len() == 64
            && text.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    }
}

/// What a pass over a file finds without decoding it.
#[derive(Clone, Debug, PartialEq)]
pub struct Fingerprint {
    /// The ID of the sound.
    pub sound: SoundId,
    /// The length in seconds, if the file has it.
    pub seconds: Option<f64>,
}

/// Reads a file in small steps to recognize its sound.
pub struct Fingerprinting {
    file: SoundFile,
    hash: Sha256,
    packets: u64,
    seconds: f64,
}

impl Fingerprinting {
    /// Opens a file.
    ///
    /// # Errors
    ///
    /// The app cannot use the file.
    pub fn open(path: &Path) -> Result<Self, SoundError> {
        Ok(Self {
            file: SoundFile::open(path)?,
            hash: Sha256::new(),
            packets: 0,
            seconds: 0.0,
        })
    }

    /// Reads a part of the file. The last step gives the result.
    ///
    /// # Errors
    ///
    /// The file cannot be read or has no sound.
    pub fn step(&mut self) -> Result<Option<Fingerprint>, SoundError> {
        let mut read = 0;
        while read < STEP_BYTES {
            let Some(packet) = self.file.next_packet()? else {
                return self.finish().map(Some);
            };
            self.packets += 1;
            self.seconds += self.file.packet_seconds(&packet);
            self.hash.update((packet.data.len() as u64).to_le_bytes());
            self.hash.update(&packet.data);
            // Many tiny parts take time too.
            read += packet.data.len().max(256);
        }
        Ok(None)
    }

    fn finish(&mut self) -> Result<Fingerprint, SoundError> {
        if self.packets == 0 {
            return Err(SoundError::Empty);
        }
        let digest = self.hash.finalize_reset();
        let text: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        Ok(Fingerprint {
            sound: SoundId::try_from(text).map_err(|_| SoundError::Empty)?,
            seconds: Some(self.seconds)
                .filter(|seconds| *seconds > 0.0)
                .or(self.file.seconds()),
        })
    }
}
