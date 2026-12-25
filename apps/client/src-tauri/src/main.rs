//! Starts the desktop app.

// Without this, Windows opens a terminal next to the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> Result<(), tauri::Error> {
    readsonance_app::run()
}
