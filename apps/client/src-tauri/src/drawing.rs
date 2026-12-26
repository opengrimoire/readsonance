//! How the web view of Linux draws. With a graphics card, `WebKitGTK` draws layers on it. Without
//! one, it does the same work with a graphics library that runs on the processor, which takes more
//! than 100 MB and makes each panel slow. Plain drawing is better there.

use std::fs::{File, read_dir};
use std::path::Path;

use tauri::WebviewWindow;
use webkit2gtk::{HardwareAccelerationPolicy, SettingsExt as _, WebViewExt as _};

/// Where Linux lists the graphics devices.
const DEVICES: &str = "/dev/dri";
/// How the name of a device that can draw for any program starts.
const DRAWS: &str = "renderD";

/// Chooses plain drawing for a window when this person has no graphics card to use.
///
/// # Errors
///
/// The window is not there anymore.
pub fn choose(window: &WebviewWindow) -> Result<(), tauri::Error> {
    if has_card(Path::new(DEVICES)) {
        return Ok(());
    }
    window.with_webview(|view| {
        if let Some(settings) = view.inner().settings() {
            settings.set_hardware_acceleration_policy(HardwareAccelerationPolicy::Never);
        }
    })
}

/// Whether a folder has a graphics device that this person can open.
fn has_card(devices: &Path) -> bool {
    let Ok(entries) = read_dir(devices) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let draws = entry.file_name().to_string_lossy().starts_with(DRAWS);
        draws
            && File::options()
                .read(true)
                .write(true)
                .open(entry.path())
                .is_ok()
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test stops at the first surprise")]

    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn a_card_counts_only_when_it_can_be_opened() {
        let folder = std::env::temp_dir().join(format!("cards-{}", std::process::id()));
        assert!(!has_card(&folder));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("card0"), "").unwrap();
        assert!(!has_card(&folder));
        let device = folder.join("renderD128");
        std::fs::write(&device, "").unwrap();
        assert!(has_card(&folder));
        std::fs::set_permissions(&device, PermissionsExt::from_mode(0o000)).unwrap();
        assert!(!has_card(&folder));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
