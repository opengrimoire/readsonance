//! Paths inside an archive.

use crate::BookError;

/// Resolves an address of a book against the file that contains it.
///
/// The result has no fragment, no query and no `.` or `..` parts.
///
/// # Errors
///
/// Returns [`BookError::Path`] for an address outside the archive, such as a web address or too
/// many `..` parts.
pub(crate) fn resolve(base_file: &str, href: &str) -> Result<String, BookError> {
    let address = href.split(['#', '?']).next().unwrap_or_default();
    let rejected = || BookError::Path(href.chars().take(200).collect());
    if has_scheme(address) || address.starts_with("//") {
        return Err(rejected());
    }
    let decoded = percent_decode(address).ok_or_else(rejected)?;
    if decoded.contains(['\\', '\0']) {
        return Err(rejected());
    }
    let mut parts: Vec<&str> = Vec::new();
    if !decoded.starts_with('/') {
        parts.extend(base_file.split('/'));
        parts.pop();
    }
    for part in decoded.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop().ok_or_else(rejected)?;
            }
            name => parts.push(name),
        }
    }
    if parts.is_empty() {
        return Err(rejected());
    }
    Ok(parts.join("/"))
}

/// The part of an address after `#`.
pub(crate) fn fragment(href: &str) -> Option<String> {
    let (_, fragment) = href.split_once('#')?;
    percent_decode(fragment).filter(|text| !text.is_empty())
}

fn has_scheme(address: &str) -> bool {
    address.split_once(':').is_some_and(|(scheme, _)| {
        !scheme.is_empty()
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    })
}

fn percent_decode(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let [first, tail @ ..] = rest {
        rest = tail;
        if *first == b'%'
            && let [high, low, after @ ..] = tail
            && let (Some(high), Some(low)) = (hex_digit(*high), hex_digit(*low))
        {
            bytes.push(high * 16 + low);
            rest = after;
        } else {
            bytes.push(*first);
        }
    }
    String::from_utf8(bytes).ok()
}

fn hex_digit(byte: u8) -> Option<u8> {
    char::from(byte)
        .to_digit(16)
        .and_then(|digit| u8::try_from(digit).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_against_the_folder_of_the_file() {
        assert_eq!(
            resolve("OEBPS/content.opf", "a.xhtml#b").unwrap(),
            "OEBPS/a.xhtml"
        );
        assert_eq!(
            resolve("OEBPS/t/a.xhtml", "../i/b%20c.png").unwrap(),
            "OEBPS/i/b c.png"
        );
        assert_eq!(resolve("a.opf", "./x//y.html").unwrap(), "x/y.html");
        assert_eq!(resolve("OEBPS/a.opf", "/root.html").unwrap(), "root.html");
    }

    #[test]
    fn rejects_addresses_outside_the_archive() {
        for href in [
            "../../etc/passwd",
            "%2e%2e/%2e%2e/x",
            "https://example.com/a",
            "file:///etc/passwd",
            "//example.com/a",
            "a\\..\\b",
            "..",
        ] {
            assert!(resolve("OEBPS/a.opf", href).is_err(), "{href}");
        }
    }

    #[test]
    fn reads_the_fragment() {
        assert_eq!(fragment("a.xhtml#ch%201").as_deref(), Some("ch 1"));
        assert_eq!(fragment("a.xhtml#"), None);
        assert_eq!(fragment("a.xhtml"), None);
    }
}
