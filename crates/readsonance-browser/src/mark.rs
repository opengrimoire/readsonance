use std::fmt::{self, Write as _};
use std::io;

const BYTES: usize = 16;

/// A random number that nobody can guess. It names one session, or proves who opens the link.
#[derive(Clone, PartialEq, Eq)]
pub struct Mark(String);

impl Mark {
    /// Makes a new one.
    ///
    /// # Errors
    ///
    /// The system has no random numbers.
    pub fn new() -> io::Result<Self> {
        let mut bytes = [0; BYTES];
        getrandom::fill(&mut bytes).map_err(io::Error::from)?;
        let mut text = String::with_capacity(2 * BYTES);
        for byte in bytes {
            let _ = write!(text, "{byte:02x}");
        }
        Ok(Self(text))
    }

    /// Its digits.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Compares in the same time wherever the first difference is.
    pub fn is(&self, other: &str) -> bool {
        self.0.len() == other.len()
            && self
                .0
                .bytes()
                .zip(other.bytes())
                .fold(0, |difference, (own, other)| difference | (own ^ other))
                == 0
    }
}

/// A mark is a secret, so a log never shows it.
impl fmt::Debug for Mark {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Mark(..)")
    }
}
