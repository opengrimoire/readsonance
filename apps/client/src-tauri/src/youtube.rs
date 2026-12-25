//! YouTube in the browser of the person: the setup of the extension, and the way between the
//! player and the tab.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use readsonance_browser::{
    Addition, Browser, Found, Kind, Order, Report, Setup, SetupError, Signal, Status, System, Video,
};
use readsonance_director::{PlayId, Signal as Heard, Source, SourceKind};
use readsonance_library::{Library, LibraryError};
use readsonance_playback::{Input, Order as Wanted, Session};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::{OnceCell, mpsc};

use crate::error::{AppError, ErrorCode};
use crate::resources::resource;
use crate::state::App;

/// The event with a new [`Status`].
pub const CHANGED: &str = "youtube-changed";
/// The folder of the native host and of the extension, in the resources of the app.
const RESOURCES: &str = "browser";
const EXTENSION: &str = "extension";
#[cfg(windows)]
const HOST: &str = "readsonance-browser-host.exe";
#[cfg(not(windows))]
const HOST: &str = "readsonance-browser-host";
/// The folder of the connection inside the data folder of the app.
const FOLDER: &str = "browser";
/// The preference with the browser of the person.
const CHOICE: &str = "youtube-browser";

/// The browser that the person uses for the music.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct Choice {
    kind: Kind,
    /// The extension answered at least once, so the person knows how it works.
    connected: bool,
}

/// What the page of the setup shows.
#[derive(Debug, Serialize)]
pub struct Overview {
    browsers: Vec<Found>,
    chosen: Option<Kind>,
    connected_before: bool,
    /// The folder that the person loads in the browser.
    folder: String,
    status: Status,
}

/// Where the setup finds its files.
#[derive(Debug)]
struct Files {
    system: System,
    folder: PathBuf,
    host: PathBuf,
    extension: PathBuf,
}

/// The link with the browser.
#[derive(Clone)]
pub struct Youtube {
    browser: Browser,
    library: Library,
    files: Arc<Files>,
    /// The setup copies files, so it waits until somebody needs it.
    setup: Arc<OnceCell<Setup>>,
}

/// What comes from the browser, in order.
pub struct News {
    /// What happened in the tab of the session.
    pub reports: mpsc::UnboundedReceiver<Report>,
    /// The videos that the person adds.
    pub additions: mpsc::UnboundedReceiver<Addition>,
}

impl Youtube {
    /// Starts to listen for the extension. The answer is `None` on a system without such browsers.
    pub fn start(
        tauri: &AppHandle,
        library: Library,
    ) -> Result<Option<(Self, News)>, Box<dyn std::error::Error>> {
        let Some(system) = system(tauri)? else {
            return Ok(None);
        };
        let folder = tauri.path().app_local_data_dir()?.join(FOLDER);
        let resources = resource(tauri, RESOURCES)?;
        let (send_report, reports) = mpsc::unbounded_channel();
        let (send_addition, additions) = mpsc::unbounded_channel();
        // The receivers only go away when the app closes.
        let browser = Browser::start(
            &folder,
            move |report| {
                let _ = send_report.send(report);
            },
            move |addition| {
                let _ = send_addition.send(addition);
            },
        )?;
        let youtube = Self {
            browser,
            library,
            files: Arc::new(Files {
                system,
                folder,
                host: resources.join(HOST),
                extension: resources.join(EXTENSION),
            }),
            setup: Arc::new(OnceCell::new()),
        };
        Ok(Some((youtube, News { reports, additions })))
    }

    /// Passes an order of the player to the tab.
    pub fn order(&self, order: Wanted) {
        if let Some(order) = translated(order) {
            self.browser.order(order);
        }
    }

    /// Passes what happens in the tab to the player.
    pub fn follow(&self, session: &Session, mut news: mpsc::UnboundedReceiver<Report>) {
        let youtube = self.clone();
        let (reports, view) = (session.reports(), session.view());
        tauri::async_runtime::spawn(async move {
            while let Some(report) = news.recv().await {
                match report {
                    Report::Connected => {
                        let volume = view.borrow().volume;
                        youtube.browser.order(Order::Volume { volume });
                        reports.send(Input::Available(SourceKind::Youtube, true));
                        if let Err(error) = youtube.remember().await {
                            eprintln!("The choice of the browser cannot be stored: {error}");
                        }
                    }
                    Report::Signal { play, signal } => match heard(signal) {
                        Some(signal) => reports.send(Input::Heard(PlayId(play), signal)),
                        None => reports.unavailable(PlayId(play)),
                    },
                    Report::Over => {
                        reports.send(Input::Available(SourceKind::Youtube, false));
                    }
                }
            }
        });
    }

    /// Gives the browser of the person the files of this version of the app.
    pub fn renew(&self) {
        let youtube = self.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(error) = youtube.reconnect().await {
                eprintln!("The files for the browser are not up to date: {error:?}");
            }
        });
    }

    async fn reconnect(&self) -> Result<(), AppError> {
        let Some(Choice { kind, .. }) = self.choice().await? else {
            return Ok(());
        };
        let setup = self.setup().await?.clone();
        blocking(move || setup.connect(kind)).await
    }

    /// Follows what the session does.
    pub fn status(&self) -> tokio::sync::watch::Receiver<Status> {
        self.browser.status()
    }

    async fn setup(&self) -> Result<&Setup, AppError> {
        let prepare = async || {
            let files = Arc::clone(&self.files);
            blocking(move || {
                let Files {
                    system,
                    folder,
                    host,
                    extension,
                } = &*files;
                Setup::prepare(system.clone(), folder, host, extension)
            })
            .await
        };
        self.setup.get_or_try_init(prepare).await
    }

    async fn choice(&self) -> Result<Option<Choice>, LibraryError> {
        self.library.preference(CHOICE).await
    }

    /// Remembers that the extension works in this browser.
    async fn remember(&self) -> Result<(), LibraryError> {
        match self.choice().await? {
            Some(choice) if !choice.connected => {
                let choice = Choice {
                    connected: true,
                    ..choice
                };
                self.library.set_preference(CHOICE, &choice).await
            }
            _ => Ok(()),
        }
    }

    async fn overview(&self) -> Result<Overview, AppError> {
        let setup = self.setup().await?;
        let choice = self.choice().await?;
        Ok(Overview {
            browsers: setup.found(),
            chosen: choice.map(|choice| choice.kind),
            connected_before: choice.is_some_and(|choice| choice.connected),
            folder: setup.extension().display().to_string(),
            status: *self.status().borrow(),
        })
    }

    async fn choose(&self, kind: Kind) -> Result<(), AppError> {
        let setup = self.setup().await?.clone();
        blocking(move || setup.connect(kind)).await?;
        let connected = match self.choice().await? {
            Some(choice) => choice.kind == kind && choice.connected,
            None => false,
        };
        let choice = Choice { kind, connected };
        Ok(self.library.set_preference(CHOICE, &choice).await?)
    }

    /// Opens the tab of a new session. The person asked for it with a button.
    async fn begin(&self) -> Result<(), AppError> {
        let choice = self.choice().await?;
        let kind = choice
            .ok_or_else(|| AppError::new(ErrorCode::Request, "no browser is chosen"))?
            .kind;
        let setup = self.setup().await?.clone();
        let mark = self
            .browser
            .begin()
            .map_err(|error| AppError::new(ErrorCode::Internal, error))?;
        let address = format!("https://www.youtube.com/#readsonance={}", mark.as_str());
        let opened = blocking(move || {
            // The person can have deleted the profile, and with it the file for the native host.
            setup.connect(kind)?;
            setup.open(kind, &address)
        });
        opened.await.inspect_err(|_| self.browser.end())
    }
}

/// Runs a step of the setup, which reads and writes files.
async fn blocking<Answer: Send + 'static>(
    step: impl FnOnce() -> Result<Answer, SetupError> + Send + 'static,
) -> Result<Answer, AppError> {
    let result = tauri::async_runtime::spawn_blocking(step).await?;
    result.map_err(|error| AppError::new(ErrorCode::Browser, error))
}

/// The folders where the browsers of this computer are.
#[cfg(target_os = "linux")]
#[allow(
    clippy::unnecessary_wraps,
    reason = "other systems have no such browsers"
)]
fn system(tauri: &AppHandle) -> Result<Option<System>, tauri::Error> {
    let programs = std::env::var_os("PATH").unwrap_or_default();
    Ok(Some(System::Linux {
        home: tauri.path().home_dir()?,
        config: tauri.path().config_dir()?,
        programs: std::env::split_paths(&programs).collect(),
    }))
}

/// The folders where the browsers of this computer are.
#[cfg(windows)]
fn system(tauri: &AppHandle) -> Result<Option<System>, tauri::Error> {
    let folder = |name| std::env::var_os(name).map(PathBuf::from);
    let programs = ["ProgramFiles", "ProgramFiles(x86)"].into_iter();
    let Some(root) = folder("SystemRoot") else {
        return Ok(None);
    };
    Ok(Some(System::Windows {
        local: tauri.path().local_data_dir()?,
        programs: programs.filter_map(folder).collect(),
        registry: root.join("System32").join("reg.exe"),
    }))
}

/// This system has no browser that can start the native host.
#[cfg(not(any(target_os = "linux", windows)))]
#[allow(clippy::unnecessary_wraps, reason = "the other systems can fail")]
fn system(_tauri: &AppHandle) -> Result<Option<System>, tauri::Error> {
    Ok(None)
}

fn translated(order: Wanted) -> Option<Order> {
    Some(match order {
        Wanted::Play(start) => {
            let Source::Youtube(video) = start.source else {
                return None;
            };
            Order::Play {
                play: start.play.0,
                video: Video::new(video.as_str())?,
                from: start.from.as_secs_f64(),
            }
        }
        Wanted::Pause(play) => Order::Pause { play: play.0 },
        Wanted::Resume(play) => Order::Resume { play: play.0 },
        Wanted::Stop(play) => Order::Stop { play: play.0 },
        Wanted::Volume(volume) => Order::Volume { volume },
        // Only a button of the person opens a tab.
        Wanted::Check => return None,
    })
}

/// What a signal means for the player. A video that is not available has no signal of its own.
fn heard(signal: Signal) -> Option<Heard> {
    Some(match signal {
        Signal::Sounding => Heard::Sounding,
        Signal::Holding => Heard::Holding,
        Signal::Blocked => Heard::Blocked,
        Signal::Ended => Heard::Ended,
        Signal::Unavailable => return None,
        Signal::Failed => Heard::Failed,
        Signal::Paused => Heard::Paused,
        Signal::Resumed => Heard::Resumed,
        Signal::Taken => Heard::Taken,
    })
}

fn of(app: &App) -> Result<&Youtube, AppError> {
    let youtube = app.music.youtube.as_ref();
    youtube.ok_or_else(|| AppError::new(ErrorCode::Request, "this device has no such browser"))
}

/// The browsers of this computer and the state of the session, or nothing where YouTube cannot
/// work.
#[tauri::command]
pub async fn youtube_overview(app: State<'_, App>) -> Result<Option<Overview>, AppError> {
    match &app.music.youtube {
        Some(youtube) => youtube.overview().await.map(Some),
        None => Ok(None),
    }
}

/// Uses this browser for YouTube from now on.
#[tauri::command]
pub async fn choose_browser(app: State<'_, App>, kind: Kind) -> Result<(), AppError> {
    of(&app)?.choose(kind).await
}

/// Opens the tab of a new session.
#[tauri::command]
pub async fn start_youtube(app: State<'_, App>) -> Result<(), AppError> {
    of(&app)?.begin().await
}

/// Shows the folder of the extension in the file manager.
#[tauri::command]
pub async fn show_extension(handle: AppHandle, app: State<'_, App>) -> Result<(), AppError> {
    let folder = of(&app)?.setup().await?.extension();
    let opened = handle.opener().open_path(text(&folder), None::<&str>);
    opened.map_err(|error| AppError::new(ErrorCode::File, error))
}

fn text(path: &Path) -> String {
    path.display().to_string()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use readsonance_director::{Change, FileId};
    use readsonance_playback::Start;

    use super::*;

    fn start(source: Source) -> Wanted {
        Wanted::Play(Start {
            play: PlayId(7),
            source,
            from: Duration::from_millis(1500),
            change: Change::Person,
            volume: None,
        })
    }

    #[test]
    fn a_play_goes_to_the_tab_only_when_it_is_a_video() {
        let video = "AAAAAAAAAAA".to_owned().try_into();
        let order = video.map(|video| translated(start(Source::Youtube(video))));
        let expected = Video::new("AAAAAAAAAAA").map(|video| Order::Play {
            play: 7,
            video,
            from: 1.5,
        });
        assert!(expected.is_some());
        assert_eq!(order.ok(), Some(expected));
        assert_eq!(translated(start(Source::File(FileId(1)))), None);
    }

    #[test]
    fn a_check_of_the_player_never_opens_the_browser() {
        assert_eq!(translated(Wanted::Check), None);
    }

    #[test]
    fn a_video_that_is_gone_is_different_from_one_that_failed() {
        assert_eq!(heard(Signal::Unavailable), None);
        assert_eq!(heard(Signal::Failed), Some(Heard::Failed));
    }
}
