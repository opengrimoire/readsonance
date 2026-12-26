//! Stable positions in a book.
//!
//! A position counts the characters of a section that carry meaning. White space, soft hyphens and
//! invisible joiners do not count, because browsers, converters and publishers change them freely.
//! A character is a Unicode scalar value, not a byte and not a UTF-16 unit.
//!
//! The reader counts in the same way in TypeScript. Both sides are tested with the same fixtures.

use serde::{Deserialize, Serialize};

/// How many counted characters the context hash covers.
pub const CONTEXT_CHARACTERS: usize = 32;

/// Whether a character counts for a position.
pub fn is_counted(character: char) -> bool {
    !matches!(
        character,
        '\u{0009}'..='\u{000D}'
            | '\u{0020}'
            | '\u{0085}'
            | '\u{00A0}'
            | '\u{00AD}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200D}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{2060}'
            | '\u{3000}'
            | '\u{FEFF}'
    )
}

/// A place in a book that survives a new layout, another device and most changes of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Locator {
    /// Index in the reading order of the book.
    pub section: u32,
    /// Counted characters before the place, in that section.
    pub offset: u32,
    /// Hash of the text around the place.
    pub context: u32,
}

/// FNV-1a over the scalar values of the text.
pub(crate) fn hash_context(characters: &[char]) -> u32 {
    characters
        .iter()
        .flat_map(|c| u32::from(*c).to_le_bytes())
        .fold(0x811C_9DC5, |hash, byte| {
            (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
        })
}

/// The counted characters that the hash of a place covers. Near the end of a section, the window
/// moves back so that it keeps its length.
fn window_start(length: usize, offset: usize) -> usize {
    offset.min(length.saturating_sub(CONTEXT_CHARACTERS))
}

pub(crate) fn context_at(counted: &[char], offset: usize) -> u32 {
    let start = window_start(counted.len(), offset);
    let end = (start + CONTEXT_CHARACTERS).min(counted.len());
    hash_context(&counted[start..end])
}

/// Finds the offset of a context in a section, as near as possible to where it was.
pub(crate) fn find_context(counted: &[char], context: u32, near: usize) -> Option<usize> {
    let near = near.min(counted.len());
    if context_at(counted, near) == context {
        return Some(near);
    }
    let last = window_start(counted.len(), counted.len());
    (0..=last)
        .filter(|start| context_at(counted, *start) == context)
        .min_by_key(|start| start.abs_diff(near))
}
