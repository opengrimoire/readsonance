//! The setup of the browsers of a false user.

#![allow(clippy::unwrap_used, reason = "a test stops at the first surprise")]
#![cfg(target_os = "linux")]

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::{Folder, HOST};
use readsonance_browser::{Access, EXTENSION_ORIGIN, Kind, Setup, SetupError, System};

/// A user with the folders of a Linux desktop.
struct User(Folder);

impl User {
    fn new() -> Self {
        let user = Self(Folder::new());
        user.write("app/extension/manifest.json", "{}");
        user.write("app/extension/icons/16.png", "small");
        user
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn install(&self, profile: &str, program: &str) {
        self.write(&format!(".config/{profile}/Local State"), "{}");
        self.write(&format!("bin/{program}"), "");
    }

    fn prepare(&self) -> Setup {
        let system = System::Linux {
            home: self.0.path().to_owned(),
            config: self.path(".config"),
            programs: vec![self.path("bin")],
        };
        let extension = self.path("app/extension");
        Setup::prepare(system, &self.path("data"), Path::new(HOST), &extension).unwrap()
    }
}

fn access(setup: &Setup) -> Vec<(Kind, Access)> {
    let found = setup.found();
    found.iter().map(|one| (one.kind, one.access)).collect()
}

#[test]
fn finds_only_the_browsers_that_are_here() {
    let user = User::new();
    assert!(user.prepare().found().is_empty());

    user.install("BraveSoftware/Brave-Browser", "brave-browser");
    // A profile that stayed after its browser was removed.
    user.write(".config/google-chrome/Local State", "{}");
    // A browser from Snap, with the small program that some systems add for it.
    fs::create_dir_all(user.path("snap/chromium")).unwrap();
    user.write("bin/chromium-browser", "");
    fs::create_dir_all(user.path(".var/app/com.microsoft.Edge")).unwrap();
    let expected = [
        (Kind::Brave, Access::New),
        (Kind::Chromium, Access::Closed),
        (Kind::Edge, Access::Closed),
    ];
    assert_eq!(access(&user.prepare()), expected);
}

#[test]
fn only_our_extension_can_start_the_host() {
    let user = User::new();
    user.install("BraveSoftware/Brave-Browser", "brave-browser");
    let setup = user.prepare();
    setup.connect(Kind::Brave).unwrap();
    assert_eq!(access(&setup), [(Kind::Brave, Access::Ready)]);

    let path = user.path(
        ".config/BraveSoftware/Brave-Browser/NativeMessagingHosts/org.opengrimoire.readsonance.json",
    );
    let text = fs::read_to_string(path).unwrap();
    let manifest: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(manifest["name"], "org.opengrimoire.readsonance");
    assert_eq!(manifest["type"], "stdio");
    assert_eq!(
        manifest["allowed_origins"],
        serde_json::json!([EXTENSION_ORIGIN])
    );
    let host = Path::new(manifest["path"].as_str().unwrap());
    assert_eq!(fs::read(host).unwrap(), fs::read(HOST).unwrap());

    let refused = setup.connect(Kind::Chrome);
    assert!(matches!(refused, Err(SetupError::Browser)));
}

#[test]
fn a_new_version_replaces_the_host_and_the_extension() {
    let user = User::new();
    user.install("chromium", "chromium");
    user.write("data/host/old/readsonance-browser-host", "old");
    let manifest = ".config/chromium/NativeMessagingHosts/org.opengrimoire.readsonance.json";
    user.write(manifest, r#"{"path": "old"}"#);
    user.write("data/extension/manifest.json", "old");
    user.write("data/extension/gone/file.js", "old");

    let setup = user.prepare();
    assert_eq!(access(&setup), [(Kind::Chromium, Access::Ready)]);
    assert!(!user.path("data/host/old").exists());
    let text = fs::read_to_string(user.path(manifest)).unwrap();
    assert!(text.contains("data/host/") && !text.contains("old"));
    let extension = setup.extension();
    assert_eq!(
        fs::read_to_string(extension.join("manifest.json")).unwrap(),
        "{}"
    );
    assert!(extension.join("icons/16.png").is_file());
    assert!(!extension.join("gone").exists());

    // The same version writes nothing.
    let written = |path: &str| fs::metadata(user.path(path)).unwrap().modified().unwrap();
    let before = written(manifest);
    user.prepare();
    assert_eq!(written(manifest), before);
}

#[test]
fn opens_an_address_without_a_shell() {
    use std::os::unix::fs::PermissionsExt as _;

    let user = User::new();
    let output = user.path("address");
    user.install("chromium", "chromium");
    user.write(
        "bin/chromium",
        &format!(
            "#!/bin/sh\nprintf '%s|%s' $# \"$1\" > '{0}.part'\nmv '{0}.part' '{0}'\n",
            output.display()
        ),
    );
    fs::set_permissions(user.path("bin/chromium"), fs::Permissions::from_mode(0o700)).unwrap();
    let address = "https://www.youtube.com/#a=$(id) b;c";
    user.prepare().open(Kind::Chromium, address).unwrap();
    let start = Instant::now();
    while !output.exists() {
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(fs::read_to_string(output).unwrap(), format!("1|{address}"));
}
