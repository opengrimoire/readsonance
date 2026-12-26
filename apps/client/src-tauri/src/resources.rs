//! Files that come with the app.

use std::path::{Path, PathBuf};

use tauri::path::BaseDirectory;
use tauri::{AppHandle, Manager};

/// Where a file or folder of the app is. A build for development has no resources, so it uses the
/// folder of the source code.
pub fn resource(tauri: &AppHandle, name: impl AsRef<Path>) -> Result<PathBuf, tauri::Error> {
    let installed = tauri.path().resolve(&name, BaseDirectory::Resource)?;
    if cfg!(debug_assertions) && !installed.exists() {
        return Ok(Path::new(env!("CARGO_MANIFEST_DIR")).join(name));
    }
    Ok(installed)
}
