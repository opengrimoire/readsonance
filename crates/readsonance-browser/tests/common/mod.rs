//! What the tests share.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// The native host that Cargo built for these tests.
pub const HOST: &str = env!("CARGO_BIN_EXE_readsonance-browser-host");

/// A folder that disappears after the test.
pub struct Folder(PathBuf);

impl Folder {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        // A socket has a short path at most, so this name is short.
        let name = format!(
            "rs-browser-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // Windows can hold a file for a moment. The system cleans its temporary folder anyway.
        std::fs::remove_dir_all(&self.0).ok();
    }
}
