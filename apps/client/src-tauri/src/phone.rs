//! What the app uses of Android. The other half is `PhonePlugin.kt`.
//!
//! The interface cannot call that plugin. It calls the commands of this app, as on a computer.

use std::fs::File;
use std::io;
use std::os::fd::{FromRawFd, RawFd};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use readsonance_library::Library;
use readsonance_music::storage::{Entries, Entry, Kind, Storage, set_storage};
use readsonance_sync::Stage;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
use tauri::{AppHandle, Manager, State, Wry};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::sync::{Mutex, OwnedMutexGuard};

use crate::controls::{Controls, Event};
use crate::error::{AppError, ErrorCode};

/// The package and the class of the other half.
const PACKAGE: &str = "org.opengrimoire.readsonance";
const CLASS: &str = "PhonePlugin";

/// The way to the code of Android.
#[derive(Clone)]
pub struct Phone {
    plugin: PluginHandle<Wry>,
    /// Held while the access to a new folder is not in the library yet, so that a scan does not give
    /// it back.
    choosing: Arc<Mutex<()>>,
}

/// Starts the other half. From then on, the music comes from the folders of the system.
pub fn plugin() -> TauriPlugin<Wry> {
    Builder::new("phone")
        .setup(|tauri, api| {
            let phone = Phone {
                plugin: api.register_android_plugin(PACKAGE, CLASS)?,
                choosing: Arc::default(),
            };
            set_storage(phone.clone());
            tauri.manage(phone);
            Ok(())
        })
        .build()
}

/// For the commands without values.
#[derive(Serialize)]
struct Nothing {}

/// For the commands without an answer.
type Done = serde::de::IgnoredAny;

#[derive(Serialize)]
struct PathValue<'a> {
    path: &'a str,
}

/// An open file, which now belongs to this code.
#[derive(Deserialize)]
struct Opened {
    file: RawFd,
}

impl Opened {
    #[expect(
        unsafe_code,
        reason = "the system gives an open file only as its number"
    )]
    fn take(self) -> File {
        // SAFETY: `PhonePlugin.kt` detached the number from its own object just before it sent it.
        // Nothing else has it or closes it, and `take` uses it only once.
        unsafe { File::from_raw_fd(self.file) }
    }
}

impl Phone {
    /// Runs a command and waits. The thread of the screen must never do this, because the command
    /// starts there.
    fn ask<Answer: DeserializeOwned>(
        &self,
        command: &str,
        values: impl Serialize,
    ) -> io::Result<Answer> {
        let answer = self.plugin.run_mobile_plugin(command, values);
        answer.map_err(io::Error::other)
    }

    async fn call<Answer: DeserializeOwned>(
        &self,
        command: &str,
        values: impl Serialize,
    ) -> Result<Answer, AppError> {
        let answer = self.plugin.run_mobile_plugin_async(command, values).await;
        answer.map_err(|error| AppError::new(ErrorCode::Internal, error))
    }

    /// Announces a new folder. The result must live until the library has it.
    pub async fn choose(&self) -> OwnedMutexGuard<()> {
        Arc::clone(&self.choosing).lock_owned().await
    }

    /// Asks for a folder with the window of the system. The app can read it from then on.
    pub async fn pick_folder(&self) -> Result<Option<PathBuf>, AppError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Picked {
            path: Option<PathBuf>,
            #[serde(default)]
            is_outside: bool,
        }
        let picked: Picked = self.call("pickFolder", Nothing {}).await?;
        if picked.is_outside {
            return Err(AppError::new(
                ErrorCode::FolderOutside,
                "the folder is not on the storage of the phone",
            ));
        }
        Ok(picked.path)
    }

    /// Gives back the access to the folders that the library does not use. It waits for the next scan
    /// when the person chooses one now.
    pub async fn keep_folders(&self, library: &Library) -> Result<(), AppError> {
        #[derive(Serialize)]
        struct Folders {
            paths: Vec<PathBuf>,
        }
        let Ok(_kept) = self.choosing.try_lock() else {
            return Ok(());
        };
        let folders = library.music_folders().await?;
        let paths = folders.into_iter().map(|folder| folder.path).collect();
        let _: Done = self.call("keepFolders", Folders { paths }).await?;
        Ok(())
    }

    /// Opens a file that the person chose just now, and gives its name.
    pub async fn open_document(&self, address: &str) -> Result<(File, Option<String>), AppError> {
        #[derive(Serialize)]
        struct Document<'a> {
            address: &'a str,
        }
        #[derive(Deserialize)]
        struct Named {
            name: Option<String>,
            #[serde(flatten)]
            opened: Opened,
        }
        let answer = self
            .plugin
            .run_mobile_plugin_async("openDocument", Document { address });
        let Named { name, opened } = answer
            .await
            .map_err(|error| AppError::new(ErrorCode::File, error))?;
        Ok((opened.take(), name))
    }

    /// Joins the player with the controls of the system.
    pub fn follow(&self, stage: Stage) {
        let phone = self.clone();
        tauri::async_runtime::spawn(async move {
            match phone.events().await {
                Ok(events) => phone.control(&stage, events).await,
                Err(error) => eprintln!("The controls of the system are off: {error:?}"),
            }
        });
    }

    async fn events(&self) -> Result<UnboundedReceiver<Event>, AppError> {
        #[derive(Serialize)]
        struct Listener {
            channel: Channel,
        }
        #[derive(Deserialize)]
        struct Told {
            event: Event,
        }
        let (send, events) = unbounded_channel();
        let channel = Channel::new(move |told: InvokeResponseBody| {
            let Told { event } = told.deserialize()?;
            // The receiver only goes away when the app closes.
            let _ = send.send(event);
            Ok(())
        });
        let _: Done = self.call("followMusic", Listener { channel }).await?;
        Ok(events)
    }

    async fn control(&self, stage: &Stage, mut events: UnboundedReceiver<Event>) {
        let mut controls = Controls::default();
        let mut view = stage.view();
        let mut last = None;
        loop {
            let shown = controls.show(&view.borrow_and_update());
            if shown != last {
                let told: Result<Done, _> = match &shown {
                    Some(shown) => self.call("showMusic", shown).await,
                    None => self.call("hideMusic", Nothing {}).await,
                };
                if let Err(error) = told {
                    eprintln!("The system does not show the music: {error:?}");
                }
                last = shown;
            }
            tokio::select! {
                changed = view.changed() => if changed.is_err() { return },
                event = events.recv() => {
                    let Some(event) = event else { return };
                    let press = controls.hear(event, &view.borrow());
                    if let Some(press) = press {
                        stage.press(press);
                    }
                }
            }
        }
    }
}

/// The folders of the person. Android gives them only through its own interface.
impl Storage for Phone {
    fn real_path(&self, folder: &Path) -> io::Result<PathBuf> {
        // These folders have no links.
        Ok(folder.to_owned())
    }

    fn list(&self, folder: &Path) -> io::Result<Entries> {
        #[derive(Deserialize)]
        struct Listed {
            entries: Vec<Found>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Found {
            name: String,
            is_folder: bool,
            bytes: i64,
            modified: i64,
        }
        let path = text(folder)?;
        let Listed { entries } = self.ask("listFolder", PathValue { path })?;
        Ok(Box::new(entries.into_iter().map(|found| {
            Ok(Entry {
                name: found.name.into(),
                kind: if found.is_folder {
                    Kind::Folder
                } else {
                    Kind::File {
                        bytes: u64::try_from(found.bytes).unwrap_or(0),
                        modified: found.modified,
                    }
                },
            })
        })))
    }

    fn open(&self, file: &Path) -> io::Result<File> {
        let path = text(file)?;
        let opened: Opened = self.ask("openFile", PathValue { path })?;
        Ok(opened.take())
    }
}

fn text(path: &Path) -> io::Result<&str> {
    path.to_str()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "the path is not text"))
}

/// Gives the bars of the system the color of the page.
#[tauri::command]
pub async fn paint_bars(
    phone: State<'_, Phone>,
    color: String,
    dark: bool,
) -> Result<(), AppError> {
    #[derive(Serialize)]
    struct Page {
        color: String,
        dark: bool,
    }
    let _: Done = phone.call("paintBars", Page { color, dark }).await?;
    Ok(())
}

/// Shows the screen of the phone. The music continues.
#[tauri::command]
pub async fn leave_app(phone: State<'_, Phone>) -> Result<(), AppError> {
    let _: Done = phone.call("leave", Nothing {}).await?;
    Ok(())
}

/// The way to the code of Android from any place that has the app.
pub fn phone(tauri: &AppHandle) -> Phone {
    tauri.state::<Phone>().inner().clone()
}
