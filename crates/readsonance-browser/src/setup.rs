//! Connects the app with the browsers of the person.
//!
//! The app changes nothing in the profile of a browser. It writes one small file that lets the
//! browser start the native host, and it copies the extension to a folder that the person loads.

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The ID that the browser computes from the key in the manifest of the extension.
pub const EXTENSION_ID: &str = "ppholpagncfpgnhjjmdfohbbbfdjocdj";
/// How the browser names the extension to the native host.
pub const EXTENSION_ORIGIN: &str = "chrome-extension://ppholpagncfpgnhjjmdfohbbbfdjocdj/";
/// The name of the native host. The extension asks the browser for it.
pub const HOST_NAME: &str = "org.opengrimoire.readsonance";

/// A browser writes this file in its profile when it runs for the first time.
const PROFILE_MARK: &str = "Local State";
const EXTENSION_FOLDER: &str = "extension";
const HOST_FOLDER: &str = "host";
/// The deepest folder of the extension.
const DEEPEST: usize = 4;

/// A family of browsers that can load the extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// Brave.
    Brave,
    /// Google Chrome.
    Chrome,
    /// Chromium.
    Chromium,
    /// Microsoft Edge.
    Edge,
}

/// Where a browser keeps its things.
#[derive(Debug)]
pub struct Known {
    /// The browser.
    pub kind: Kind,
    /// Its name, which is the same in every language.
    pub name: &'static str,
    /// Its profile in `~/.config`.
    linux_profile: &'static str,
    /// The names of its program in the folders of `PATH`.
    linux_programs: &'static [&'static str],
    /// Its folder in `~/snap`, and in `~/.var/app` for Flatpak.
    sandboxes: [Option<&'static str>; 2],
    /// Its folder below the folders for programs and for local data.
    windows_folder: &'static str,
    windows_program: &'static str,
    /// Its key in the registry, below `HKCU\Software`.
    windows_key: &'static str,
}

/// All of them.
pub const BROWSERS: [Known; 4] = [
    Known {
        kind: Kind::Brave,
        name: "Brave",
        linux_profile: "BraveSoftware/Brave-Browser",
        linux_programs: &["brave-browser", "brave-browser-stable", "brave"],
        sandboxes: [Some("brave"), Some("com.brave.Browser")],
        windows_folder: r"BraveSoftware\Brave-Browser",
        windows_program: "brave.exe",
        windows_key: r"BraveSoftware\Brave-Browser",
    },
    Known {
        kind: Kind::Chrome,
        name: "Google Chrome",
        linux_profile: "google-chrome",
        linux_programs: &["google-chrome", "google-chrome-stable"],
        sandboxes: [None, Some("com.google.Chrome")],
        windows_folder: r"Google\Chrome",
        windows_program: "chrome.exe",
        windows_key: r"Google\Chrome",
    },
    Known {
        kind: Kind::Chromium,
        name: "Chromium",
        linux_profile: "chromium",
        linux_programs: &["chromium", "chromium-browser"],
        sandboxes: [Some("chromium"), Some("org.chromium.Chromium")],
        windows_folder: "Chromium",
        windows_program: "chrome.exe",
        windows_key: "Chromium",
    },
    Known {
        kind: Kind::Edge,
        name: "Microsoft Edge",
        linux_profile: "microsoft-edge",
        linux_programs: &["microsoft-edge", "microsoft-edge-stable"],
        sandboxes: [None, Some("com.microsoft.Edge")],
        windows_folder: r"Microsoft\Edge",
        windows_program: "msedge.exe",
        windows_key: r"Microsoft\Edge",
    },
];

/// The folders of the system.
#[derive(Clone, Debug)]
pub enum System {
    /// A Linux desktop.
    Linux {
        /// The home folder.
        home: PathBuf,
        /// The folder for settings, usually `~/.config`.
        config: PathBuf,
        /// The folders of `PATH`.
        programs: Vec<PathBuf>,
    },
    /// Windows.
    Windows {
        /// The folder for the data of programs on this computer.
        local: PathBuf,
        /// The folders for programs.
        programs: Vec<PathBuf>,
        /// The program that changes the registry.
        registry: PathBuf,
    },
}

/// What the app can do with a browser on this computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Access {
    /// The browser can start the native host.
    Ready,
    /// The app did not set it up yet.
    New,
    /// It comes from Snap or Flatpak, which do not let it start other programs.
    Closed,
}

/// A browser on this computer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Found {
    /// The browser.
    pub kind: Kind,
    /// Its name.
    pub name: &'static str,
    /// What the app can do with it.
    pub access: Access,
}

/// The setup did not work.
#[derive(Debug, thiserror::Error)]
pub enum SetupError {
    /// A file or folder cannot be read or written.
    #[error("{path}: {reason}")]
    File {
        /// The place.
        path: PathBuf,
        /// What is wrong.
        reason: io::Error,
    },
    /// The browser is not here, or it cannot start other programs.
    #[error("this browser cannot be used")]
    Browser,
    /// Windows did not accept the entry for the native host.
    #[error("the registry was not changed: {0}")]
    Registry(String),
    /// The browser did not start.
    #[error("the browser did not start: {0}")]
    Start(io::Error),
    /// The path is not UTF-8, so the browser cannot read it.
    #[error("the browser cannot read this path: {0}")]
    Path(PathBuf),
}

/// Sets up the browsers of one user.
#[derive(Clone, Debug)]
pub struct Setup {
    system: System,
    /// The folder of the link. The host and the extension go here too.
    folder: PathBuf,
    /// The copy of the host that browsers start.
    host: PathBuf,
}

impl Setup {
    /// Copies the host and the extension of this version of the app to `folder`, and shows the new
    /// host to the browsers that knew an old one.
    ///
    /// # Errors
    ///
    /// A file cannot be read or written.
    pub fn prepare(
        system: System,
        folder: &Path,
        host: &Path,
        extension: &Path,
    ) -> Result<Self, SetupError> {
        let setup = Self {
            system,
            folder: folder.to_owned(),
            host: install_host(host, &folder.join(HOST_FOLDER))?,
        };
        mirror(extension, &setup.extension(), 0)?;
        for known in &BROWSERS {
            if setup.manifest(known).is_file() {
                setup.register(known)?;
            }
        }
        Ok(setup)
    }

    /// The folder that the person loads in the browser.
    pub fn extension(&self) -> PathBuf {
        self.folder.join(EXTENSION_FOLDER)
    }

    /// The browsers on this computer.
    pub fn found(&self) -> Vec<Found> {
        let access = |known: &Known| {
            if self.program(known).is_some() && self.profile(known).join(PROFILE_MARK).is_file() {
                let is_ready = self.manifest(known).is_file();
                return Some(if is_ready { Access::Ready } else { Access::New });
            }
            self.is_closed(known).then_some(Access::Closed)
        };
        BROWSERS
            .iter()
            .filter_map(|known| {
                Some(Found {
                    kind: known.kind,
                    name: known.name,
                    access: access(known)?,
                })
            })
            .collect()
    }

    /// Lets a browser start the native host, only for our extension.
    ///
    /// # Errors
    ///
    /// The browser cannot be used, or the system does not accept the change.
    pub fn connect(&self, kind: Kind) -> Result<(), SetupError> {
        let found = self.found();
        let is_open = found
            .iter()
            .any(|found| found.kind == kind && found.access != Access::Closed);
        if !is_open {
            return Err(SetupError::Browser);
        }
        self.register(known(kind)?)
    }

    /// Opens an address in a new tab. The browser stays open when the app ends.
    ///
    /// # Errors
    ///
    /// The browser is not here, or it does not start.
    pub fn open(&self, kind: Kind, address: &str) -> Result<(), SetupError> {
        let program = self.program(known(kind)?).ok_or(SetupError::Browser)?;
        let mut command = Command::new(program);
        command
            .arg(address)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        leave_group(&mut command);
        let mut child = command.spawn().map_err(SetupError::Start)?;
        // Without this, a browser that ends before the app stays in the list of processes.
        std::thread::spawn(move || child.wait());
        Ok(())
    }

    fn register(&self, known: &Known) -> Result<(), SetupError> {
        #[derive(Serialize)]
        struct Manifest<'a> {
            name: &'a str,
            description: &'a str,
            path: &'a str,
            r#type: &'a str,
            allowed_origins: [&'a str; 1],
        }

        let manifest = Manifest {
            name: HOST_NAME,
            description: "Lets Readsonance control the music in one YouTube tab.",
            path: text(&self.host)?,
            r#type: "stdio",
            allowed_origins: [EXTENSION_ORIGIN],
        };
        let path = self.manifest(known);
        let bytes = serde_json::to_vec_pretty(&manifest).map_err(io::Error::from);
        bytes
            .and_then(|bytes| write_if_changed(&path, &bytes))
            .map_err(at(&path))?;
        if let System::Windows { registry, .. } = &self.system {
            let key = format!(
                r"HKCU\Software\{}\NativeMessagingHosts\{HOST_NAME}",
                known.windows_key
            );
            add_key(registry, &key, text(&path)?)?;
        }
        Ok(())
    }

    /// The file that tells a browser about the native host. On Windows the registry points to it.
    fn manifest(&self, known: &Known) -> PathBuf {
        let name = format!("{HOST_NAME}.json");
        match &self.system {
            System::Linux { .. } => self.profile(known).join("NativeMessagingHosts").join(name),
            System::Windows { .. } => {
                let folder = known.windows_folder.replace('\\', "-");
                self.folder.join(folder).join(name)
            }
        }
    }

    fn profile(&self, known: &Known) -> PathBuf {
        match &self.system {
            System::Linux { config, .. } => config.join(known.linux_profile),
            System::Windows { local, .. } => local.join(known.windows_folder).join("User Data"),
        }
    }

    fn program(&self, known: &Known) -> Option<PathBuf> {
        match &self.system {
            System::Linux { programs, .. } => programs
                .iter()
                .filter(|folder| {
                    !folder.starts_with("/snap") && !folder.ends_with("flatpak/exports/bin")
                })
                .flat_map(|folder| known.linux_programs.iter().map(|name| folder.join(name)))
                .find(|path| path.is_file()),
            System::Windows {
                local, programs, ..
            } => std::iter::once(local)
                .chain(programs)
                .map(|folder| {
                    folder
                        .join(known.windows_folder)
                        .join("Application")
                        .join(known.windows_program)
                })
                .find(|path| path.is_file()),
        }
    }

    /// Whether the browser is here, but only in a sandbox.
    fn is_closed(&self, known: &Known) -> bool {
        let System::Linux { home, .. } = &self.system else {
            return false;
        };
        let [snap, flatpak] = known.sandboxes;
        snap.is_some_and(|name| home.join("snap").join(name).is_dir())
            || flatpak.is_some_and(|name| home.join(".var/app").join(name).is_dir())
    }
}

fn known(kind: Kind) -> Result<&'static Known, SetupError> {
    BROWSERS
        .iter()
        .find(|known| known.kind == kind)
        .ok_or(SetupError::Browser)
}

fn at(path: &Path) -> impl FnOnce(io::Error) -> SetupError {
    let path = path.to_owned();
    move |reason| SetupError::File { path, reason }
}

fn text(path: &Path) -> Result<&str, SetupError> {
    path.to_str()
        .ok_or_else(|| SetupError::Path(path.to_owned()))
}

/// Puts the host in a folder with the name of its contents. A browser can still run an old one, so
/// the new one never replaces it in place.
fn install_host(source: &Path, folder: &Path) -> Result<PathBuf, SetupError> {
    let bytes = fs::read(source).map_err(at(source))?;
    let mut name = String::new();
    for byte in &Sha256::digest(&bytes)[..8] {
        let _ = write!(name, "{byte:02x}");
    }
    let file = source
        .file_name()
        .ok_or_else(|| SetupError::Path(source.to_owned()))?;
    let target = folder.join(&name).join(file);
    write_if_changed(&target, &bytes).map_err(at(&target))?;
    allow_to_run(&target).map_err(at(&target))?;
    for entry in fs::read_dir(folder).map_err(at(folder))? {
        let entry = entry.map_err(at(folder))?;
        if entry.file_name() != name.as_str() {
            // Windows keeps a program that runs. The next start of the app removes it.
            let _ = fs::remove_dir_all(entry.path());
        }
    }
    Ok(target)
}

/// Makes `target` equal to `source`, and writes only what is different.
fn mirror(source: &Path, target: &Path, depth: usize) -> Result<(), SetupError> {
    if depth > DEEPEST {
        return Err(at(source)(io::ErrorKind::InvalidInput.into()));
    }
    fs::create_dir_all(target).map_err(at(target))?;
    for entry in fs::read_dir(source).map_err(at(source))? {
        let entry = entry.map_err(at(source))?;
        let (from, to) = (entry.path(), target.join(entry.file_name()));
        if entry.file_type().map_err(at(&from))?.is_dir() {
            mirror(&from, &to, depth + 1)?;
        } else {
            let bytes = fs::read(&from).map_err(at(&from))?;
            write_if_changed(&to, &bytes).map_err(at(&to))?;
        }
    }
    for entry in fs::read_dir(target).map_err(at(target))? {
        let entry = entry.map_err(at(target))?;
        if source.join(entry.file_name()).exists() {
            continue;
        }
        let path = entry.path();
        let removed = if entry.file_type().map_err(at(&path))?.is_dir() {
            fs::remove_dir_all(&path)
        } else {
            fs::remove_file(&path)
        };
        removed.map_err(at(&path))?;
    }
    Ok(())
}

fn write_if_changed(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if fs::read(path).is_ok_and(|now| now == bytes) {
        return Ok(());
    }
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut part = path.as_os_str().to_owned();
    part.push(".part");
    fs::write(&part, bytes)?;
    fs::rename(part, path)
}

#[cfg(unix)]
fn allow_to_run(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;

    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
}

#[cfg(not(unix))]
#[allow(clippy::unnecessary_wraps, reason = "the other systems can fail")]
fn allow_to_run(_path: &Path) -> io::Result<()> {
    Ok(())
}

/// A signal to the app, such as Ctrl+C in a terminal, must not reach the browser.
#[cfg(unix)]
fn leave_group(command: &mut Command) {
    use std::os::unix::process::CommandExt as _;

    command.process_group(0);
}

#[cfg(not(unix))]
fn leave_group(_command: &mut Command) {}

fn add_key(registry: &Path, key: &str, value: &str) -> Result<(), SetupError> {
    let mut command = Command::new(registry);
    command
        .args(["add", key, "/ve", "/t", "REG_SZ", "/d", value, "/f"])
        .stdin(Stdio::null());
    hide_window(&mut command);
    let output = command
        .output()
        .map_err(|error| SetupError::Registry(error.to_string()))?;
    if output.status.success() {
        Ok(())
    } else {
        let reason = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        Err(SetupError::Registry(reason))
    }
}

#[cfg(windows)]
fn hide_window(command: &mut Command) {
    use std::os::windows::process::CommandExt as _;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_window(_command: &mut Command) {}
