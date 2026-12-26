use std::fmt;

use serde::{Deserialize, Serialize};

/// The text is not an ID.
#[derive(Debug, thiserror::Error)]
#[error("the ID is not valid")]
pub struct InvalidId;

fn is_hexadecimal(text: &str, length: usize) -> bool {
    text.len() == length
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

macro_rules! hexadecimal_id {
    ($(#[$meta:meta])* $name:ident, $length:literal) => {
        $(#[$meta])*
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(String);

        impl $name {
            /// The ID as lowercase hexadecimal text.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl TryFrom<String> for $name {
            type Error = InvalidId;

            fn try_from(text: String) -> Result<Self, Self::Error> {
                if is_hexadecimal(&text, $length) {
                    Ok(Self(text))
                } else {
                    Err(InvalidId)
                }
            }
        }

        impl From<$name> for String {
            fn from(id: $name) -> Self {
                id.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(&self.0)
            }
        }
    };
}

hexadecimal_id!(
    /// A book: the SHA-256 of the file that the person added. It is safe as the name of a file.
    BookId,
    64
);

hexadecimal_id!(
    /// A device: a random number that the first start creates.
    DeviceId,
    32
);

hexadecimal_id!(
    /// A certificate: the SHA-256 of its bytes.
    Fingerprint,
    64
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_cannot_be_a_path() {
        assert!(BookId::try_from("../".repeat(21) + "a").is_err());
        assert!(BookId::try_from("A".repeat(64)).is_err());
        assert!(BookId::try_from("a".repeat(63)).is_err());
        assert!(BookId::try_from("a".repeat(64)).is_ok());
    }
}
