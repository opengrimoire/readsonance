//! Reading and writing of lab files, with the path in every error.

use std::fs;
use std::io::Write;
use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;

/// Any failure of the lab, with enough text to understand it.
pub type LabError = Box<dyn std::error::Error>;

/// Reads a JSON file.
pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, LabError> {
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()).into())
}

/// Reads a file with one JSON value per line.
#[allow(
    dead_code,
    reason = "the labels and the catalog use it from the next step on"
)]
pub fn read_lines<T: DeserializeOwned>(path: &Path) -> Result<Vec<T>, LabError> {
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(index, line)| {
            serde_json::from_str(line)
                .map_err(|error| format!("{}:{}: {error}", path.display(), index + 1).into())
        })
        .collect()
}

/// Writes one JSON value per line.
pub fn write_lines<T: Serialize>(path: &Path, values: &[T]) -> Result<(), LabError> {
    let mut output = Vec::new();
    for value in values {
        serde_json::to_writer(&mut output, value)?;
        output.write_all(b"\n")?;
    }
    fs::write(path, output).map_err(|error| format!("{}: {error}", path.display()).into())
}
