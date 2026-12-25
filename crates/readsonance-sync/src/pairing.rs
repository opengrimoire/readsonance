//! How two devices of a person start to trust each other.
//!
//! One device shows a code, and the other scans it or the person types it. The code holds a secret
//! that works once and for a few minutes. Each device proves that it knows the secret together with
//! the certificates of both, so somebody between them cannot pass as one of them.

use std::fmt::Write;
use std::net::SocketAddr;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use qrcode::{Color, EcLevel, QrCode};
use readsonance_library::Fingerprint;
use ring::hmac;
use serde::{Deserialize, Serialize};
use tokio::time::Instant;

use crate::error::SyncError;

/// How long a code works.
pub const CODE_LIFE: Duration = Duration::from_secs(5 * 60);
/// How many times a device can try a code. A person who types needs a few.
const MOST_ATTEMPTS: u8 = 5;
/// The bytes of a secret. Nobody can guess this many while the code works, and also not later from
/// a proof.
const SECRET_BYTES: usize = 10;
/// The characters of a secret, with five bits each.
const SECRET_LENGTH: usize = SECRET_BYTES * 8 / 5;
/// The characters of a group, so that a code is easy to read.
const GROUP: usize = 4;
/// The start of a code for the camera. The number is its version.
const SCHEME: &str = "READSONANCE1";
/// Separates the parts of a code for the camera.
const SEPARATOR: char = '/';
/// The most addresses in a code.
const MOST_ADDRESSES: usize = 4;
/// The digits of Crockford's base 32, without those that look like another one.
const DIGITS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Which side of the connection makes a proof. One side cannot send back what it got.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Side {
    /// The device that calls, which got the code.
    Calls,
    /// The device that listens, which shows the code.
    Listens,
}

/// Proves that a device knows the secret.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Proof(Vec<u8>);

/// The secret of a code.
#[derive(Clone)]
pub(crate) struct Secret([u8; SECRET_BYTES]);

impl Secret {
    fn new() -> Result<Self, SyncError> {
        let mut bytes = [0; SECRET_BYTES];
        getrandom::fill(&mut bytes)?;
        Ok(Self(bytes))
    }

    pub(crate) fn proof(&self, side: Side, caller: &Fingerprint, listener: &Fingerprint) -> Proof {
        let text = proven(side, caller, listener);
        Proof(hmac::sign(&self.key(), text.as_bytes()).as_ref().to_vec())
    }

    pub(crate) fn verifies(
        &self,
        proof: &Proof,
        side: Side,
        caller: &Fingerprint,
        listener: &Fingerprint,
    ) -> bool {
        let text = proven(side, caller, listener);
        hmac::verify(&self.key(), text.as_bytes(), &proof.0).is_ok()
    }

    fn key(&self) -> hmac::Key {
        hmac::Key::new(hmac::HMAC_SHA256, &self.0)
    }

    fn digits(&self) -> String {
        let number = self
            .0
            .iter()
            .fold(0_u128, |number, byte| number << 8 | u128::from(*byte));
        (0..SECRET_LENGTH)
            .rev()
            .map(|index| char::from(DIGITS[(number >> (5 * index)) as usize % DIGITS.len()]))
            .collect()
    }

    /// Reads what a person typed: small letters, spaces and the letters that look like a digit are
    /// fine.
    fn read(text: &str) -> Option<Self> {
        let mut number = 0_u128;
        let mut length = 0;
        for character in text.chars().filter(|&c| !c.is_whitespace() && c != '-') {
            let digit = match character.to_ascii_uppercase() {
                'O' => '0',
                'I' | 'L' => '1',
                other => other,
            };
            let value = DIGITS.iter().position(|&one| char::from(one) == digit)?;
            length += 1;
            if length > SECRET_LENGTH {
                return None;
            }
            number = number << 5 | value as u128;
        }
        let bytes = number.to_be_bytes();
        let secret = bytes.last_chunk::<SECRET_BYTES>()?;
        (length == SECRET_LENGTH).then_some(Self(*secret))
    }
}

fn proven(side: Side, caller: &Fingerprint, listener: &Fingerprint) -> String {
    let side = match side {
        Side::Calls => "calls",
        Side::Listens => "listens",
    };
    format!("{SCHEME} {side} {caller} {listener}")
}

/// What the other device needs to pair: what the camera saw or the person typed.
pub struct Code {
    pub(crate) secret: Secret,
    /// The certificate of the device that shows the code. A typed code does not have it.
    pub(crate) fingerprint: Option<Fingerprint>,
    /// Where that device can be.
    pub(crate) addresses: Vec<SocketAddr>,
}

impl Code {
    /// Reads a code.
    ///
    /// # Errors
    ///
    /// The text is not a code.
    pub fn read(text: &str) -> Result<Self, SyncError> {
        Self::parts(text.trim()).ok_or(SyncError::NotACode)
    }

    fn parts(text: &str) -> Option<Self> {
        let mut parts = text.split(SEPARATOR);
        if parts.next() != Some(SCHEME) {
            return Some(Self {
                secret: Secret::read(text)?,
                fingerprint: None,
                addresses: Vec::new(),
            });
        }
        let secret = Secret::read(parts.next()?)?;
        let fingerprint = Fingerprint::try_from(parts.next()?.to_ascii_lowercase()).ok()?;
        let addresses: Vec<SocketAddr> = parts
            .map(|address| address.parse().ok())
            .collect::<Option<_>>()?;
        (addresses.len() <= MOST_ADDRESSES).then_some(Self {
            secret,
            fingerprint: Some(fingerprint),
            addresses,
        })
    }
}

/// A code that this device shows.
#[derive(Clone)]
struct Invitation {
    secret: Secret,
    until: Instant,
    attempts: u8,
}

/// The code that this device shows, if there is one.
#[derive(Default)]
pub(crate) struct Invitations(Mutex<Option<Invitation>>);

/// A new code, in its two forms.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Shown {
    /// For a person who types it.
    pub text: String,
    /// For a camera. It holds only characters that make a small picture.
    pub link: String,
    /// The picture of the link for a camera: rows of cells, where `true` is dark.
    pub picture: Vec<Vec<bool>>,
}

impl Invitations {
    /// Makes a new code. The one before stops working.
    pub(crate) fn open(
        &self,
        fingerprint: &Fingerprint,
        addresses: &[SocketAddr],
    ) -> Result<Shown, SyncError> {
        let secret = Secret::new()?;
        let digits = secret.digits();
        let mut link = format!("{SCHEME}{SEPARATOR}{digits}{SEPARATOR}{fingerprint}");
        link.make_ascii_uppercase();
        for address in addresses.iter().take(MOST_ADDRESSES) {
            let _ = write!(link, "{SEPARATOR}{address}");
        }
        let mut text = String::new();
        for (index, digit) in digits.chars().enumerate() {
            if index > 0 && index % GROUP == 0 {
                text.push(' ');
            }
            text.push(digit);
        }
        *self.lock() = Some(Invitation {
            secret,
            until: Instant::now() + CODE_LIFE,
            attempts: MOST_ATTEMPTS,
        });
        Ok(Shown {
            picture: picture(&link)?,
            text,
            link,
        })
    }

    pub(crate) fn close(&self) {
        *self.lock() = None;
    }

    /// When the code stops working, if there is one that works.
    pub(crate) fn until(&self) -> Option<Instant> {
        self.current().map(|invitation| invitation.until)
    }

    /// Uses the code for a device that proves that it knows it. Each wrong proof costs an attempt.
    pub(crate) fn accept(
        &self,
        proof: &Proof,
        caller: &Fingerprint,
        listener: &Fingerprint,
    ) -> Option<Secret> {
        let mut place = self.lock();
        let invitation = place.as_mut().filter(|one| one.until > Instant::now())?;
        if invitation
            .secret
            .verifies(proof, Side::Calls, caller, listener)
        {
            return place.take().map(|invitation| invitation.secret);
        }
        invitation.attempts -= 1;
        if invitation.attempts == 0 {
            *place = None;
        }
        None
    }

    fn current(&self) -> Option<Invitation> {
        let place = self.lock();
        place.clone().filter(|one| one.until > Instant::now())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Invitation>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Draws a link. A cell of a screen is always sharp, so a low correction of errors is enough.
fn picture(link: &str) -> Result<Vec<Vec<bool>>, SyncError> {
    let code = QrCode::with_error_correction_level(link, EcLevel::L)
        .map_err(|_| SyncError::Wrong("link"))?;
    let cells: Vec<bool> = code
        .to_colors()
        .into_iter()
        .map(|cell| cell == Color::Dark)
        .collect();
    Ok(cells.chunks(code.width()).map(<[bool]>::to_vec).collect())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "a test stops at the first surprise")]
mod tests {
    use super::*;

    fn fingerprint(digit: &str) -> Fingerprint {
        Fingerprint::try_from(digit.repeat(64)).unwrap()
    }

    fn proof_of(code: &Code, caller: &Fingerprint, listener: &Fingerprint) -> Proof {
        code.secret.proof(Side::Calls, caller, listener)
    }

    #[tokio::test]
    async fn both_forms_of_a_code_hold_the_same_secret() {
        let address: SocketAddr = "192.168.1.5:41733".parse().unwrap();
        let listener = fingerprint("a");
        let shown = Invitations::default().open(&listener, &[address]).unwrap();
        assert!(
            shown
                .picture
                .iter()
                .all(|row| row.len() == shown.picture.len())
        );
        let scanned = Code::read(&shown.link).unwrap();
        assert_eq!(scanned.addresses, [address]);
        assert_eq!(scanned.fingerprint, Some(listener));
        let typed = shown
            .text
            .to_lowercase()
            .replace('0', "o")
            .replace('1', "l");
        let typed = Code::read(&format!(" {} ", typed.replace(' ', "-"))).unwrap();
        assert_eq!(typed.secret.0, scanned.secret.0);
        assert_eq!(typed.fingerprint, None);
        let is_small = |character: char| {
            character.is_ascii_digit()
                || character.is_ascii_uppercase()
                || "/.:".contains(character)
        };
        assert!(shown.link.chars().all(is_small));
    }

    #[test]
    fn other_texts_are_not_codes() {
        let good = "0123 4567 89AB CDEF";
        assert!(Code::read(good).is_ok());
        for text in [
            "",
            "0123",
            "0123 4567 89AB CDEU",
            "0123 4567 89AB CDEFG",
            "https://example.org",
            "READSONANCE1/0123456789ABCDEF",
            "READSONANCE1/0123456789ABCDEF/AA/1.2.3.4:5",
        ] {
            assert!(matches!(Code::read(text), Err(SyncError::NotACode)));
        }
    }

    #[tokio::test]
    async fn a_code_works_once() {
        let invitations = Invitations::default();
        let (caller, listener) = (fingerprint("a"), fingerprint("b"));
        let shown = invitations.open(&listener, &[]).unwrap();
        let proof = proof_of(&Code::read(&shown.text).unwrap(), &caller, &listener);
        assert!(invitations.until().is_some());
        assert!(invitations.accept(&proof, &caller, &listener).is_some());
        assert!(invitations.accept(&proof, &caller, &listener).is_none());
        assert!(invitations.until().is_none());
    }

    #[tokio::test]
    async fn a_proof_counts_only_for_its_devices_and_its_side() {
        let invitations = Invitations::default();
        let (caller, listener) = (fingerprint("a"), fingerprint("b"));
        let shown = invitations.open(&listener, &[]).unwrap();
        let code = Code::read(&shown.text).unwrap();
        let proof = proof_of(&code, &caller, &listener);
        let other = fingerprint("c");
        assert!(invitations.accept(&proof, &other, &listener).is_none());
        assert!(invitations.accept(&proof, &caller, &other).is_none());
        let answer = code.secret.proof(Side::Listens, &caller, &listener);
        assert!(invitations.accept(&answer, &caller, &listener).is_none());
        assert!(invitations.accept(&proof, &caller, &listener).is_some());
    }

    #[tokio::test]
    async fn a_code_ends_after_some_attempts() {
        let invitations = Invitations::default();
        let (caller, listener) = (fingerprint("a"), fingerprint("b"));
        let shown = invitations.open(&listener, &[]).unwrap();
        let proof = proof_of(&Code::read(&shown.text).unwrap(), &caller, &listener);
        for _ in 0..MOST_ATTEMPTS {
            let wrong = Proof(vec![0; 32]);
            assert!(invitations.accept(&wrong, &caller, &listener).is_none());
        }
        assert!(invitations.accept(&proof, &caller, &listener).is_none());
    }

    #[tokio::test(start_paused = true)]
    async fn a_code_ends_after_some_minutes() {
        let invitations = Invitations::default();
        let (caller, listener) = (fingerprint("a"), fingerprint("b"));
        let shown = invitations.open(&listener, &[]).unwrap();
        let proof = proof_of(&Code::read(&shown.text).unwrap(), &caller, &listener);
        tokio::time::advance(CODE_LIFE).await;
        assert!(invitations.until().is_none());
        assert!(invitations.accept(&proof, &caller, &listener).is_none());
    }
}
