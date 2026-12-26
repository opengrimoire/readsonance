//! The music of the person: its folders, its tags and the player.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use readsonance_analysis::{Analysis, Status, Subject};
use readsonance_director::{Source, SourceKind};
use readsonance_library::{Correction, Library, MusicCount, ScanProgress};
use readsonance_music::catalog::{TrackId, starter};
use readsonance_music::folder::FileProblem;
use readsonance_music::vocabulary::Vocals;
use readsonance_playback::{Pool, Session, SystemOutput, TagsFrom, TagsSummary};
use readsonance_sync::{Calls, Devices, Press, Read, Stage, StageView, Times};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};
#[cfg(desktop)]
use tauri_plugin_dialog::DialogExt;
#[cfg(desktop)]
use tokio::sync::oneshot;
use tokio::sync::{Notify, watch};

use crate::error::AppError;
#[cfg(desktop)]
use crate::error::ErrorCode;
use crate::state::App;
use crate::videos::{self, NamedTrack};
use crate::youtube::{CHANGED, Youtube};

/// The event with a new [`StageView`].
const PLAYER_CHANGED: &str = "player-changed";
/// The event with a new [`ScanStatus`].
const SCAN_CHANGED: &str = "scan-changed";
/// The event that says that the tracks or their tags changed.
const TRACKS_CHANGED: &str = "tracks-changed";
/// The window gets each kind of change at most this often, because a scan has thousands.
const LEAST_STEP: Duration = Duration::from_millis(100);

/// What the scan of the folders does now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case", tag = "state")]
pub enum ScanStatus {
    /// Nothing.
    Idle,
    /// It looks for files that changed, and opens them.
    Scanning {
        /// The files that it opened.
        done: usize,
        /// The files that it has to open. It is 0 until it knows them.
        total: usize,
    },
    /// It stopped with an error.
    Failed {
        /// The technical reason.
        detail: String,
    },
}

/// The music of the app.
pub struct Music {
    /// Plays the music of this device.
    pub session: Session,
    /// Decides on which device the music plays. All that the person reads and presses goes here.
    pub stage: Stage,
    /// The way to YouTube, on a system where it can work.
    pub youtube: Option<Youtube>,
    scan: watch::Receiver<ScanStatus>,
    scan_wanted: Arc<Notify>,
}

impl Music {
    /// Starts the player, and joins it with the analysis and the window.
    pub async fn start(
        tauri: &AppHandle,
        library: Library,
        analysis: &Analysis,
        devices: Devices,
        calls: Calls,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        // Local music plays also when the way to the browser does not work.
        let link = Youtube::start(tauri, library.clone()).unwrap_or_else(|error| {
            eprintln!("YouTube cannot be used: {error}");
            None
        });
        let (youtube, news) = link.unzip();
        let tab = youtube.clone();
        let orders = move |order| {
            if let Some(tab) = &tab {
                tab.order(order);
            }
        };
        let (session, run) =
            Session::start(library.clone(), starter()?, SystemOutput, orders).await?;
        tauri::async_runtime::spawn(run);
        if let (Some(youtube), Some(news)) = (&youtube, news) {
            youtube.renew();
            youtube.follow(&session, news.reports);
            videos::follow(
                tauri.clone(),
                library.clone(),
                session.clone(),
                news.additions,
            );
            send_changes(tauri.clone(), youtube.status(), CHANGED, |status| *status);
        }
        let tab = youtube.clone();
        let open_tab = move || open_tab(tab.clone());
        let (stage, run) = Stage::start(
            session.clone(),
            library.clone(),
            devices,
            calls,
            open_tab,
            Times::default(),
        );
        tauri::async_runtime::spawn(run);
        follow_analysis(session.clone(), stage.clone(), analysis);
        send_changes(
            tauri.clone(),
            stage.view(),
            PLAYER_CHANGED,
            StageView::clone,
        );
        send_changes(tauri.clone(), session.pool(), TRACKS_CHANGED, |_| ());

        let (status, scan) = watch::channel(ScanStatus::Idle);
        let scan_wanted = Arc::new(Notify::new());
        scan_wanted.notify_one();
        let scanner = Scanner {
            library,
            session: session.clone(),
            analysis: analysis.clone(),
            status,
            wanted: Arc::clone(&scan_wanted),
            #[cfg(mobile)]
            phone: crate::phone::phone(tauri),
        };
        tauri::async_runtime::spawn(scanner.run());
        send_changes(tauri.clone(), scan.clone(), SCAN_CHANGED, ScanStatus::clone);
        Ok(Self {
            session,
            stage,
            youtube,
            scan,
            scan_wanted,
        })
    }
}

/// Sends the last value to the window after it changes.
pub fn send_changes<Value, Payload>(
    window: AppHandle,
    mut values: watch::Receiver<Value>,
    event: &'static str,
    read: fn(&Value) -> Payload,
) where
    Value: Send + Sync + 'static,
    Payload: Serialize + Clone + Send + 'static,
{
    tauri::async_runtime::spawn(async move {
        while values.changed().await.is_ok() {
            let payload = read(&values.borrow_and_update());
            if let Err(error) = window.emit(event, payload) {
                eprintln!("The window did not get an event: {error}");
            }
            tokio::time::sleep(LEAST_STEP).await;
        }
    });
}

/// Opens the tab of YouTube, because the person asked for it on another device.
fn open_tab(youtube: Option<Youtube>) {
    tauri::async_runtime::spawn(async move {
        let Some(youtube) = youtube else { return };
        if let Err(error) = youtube.begin_from_afar().await {
            eprintln!("The tab of YouTube cannot be opened: {error:?}");
        }
    });
}

/// Gives the scenes and the tracks that the analysis finds to the player.
fn follow_analysis(session: Session, stage: Stage, analysis: &Analysis) {
    let mut cues = analysis.cues();
    tauri::async_runtime::spawn(async move {
        while cues.changed().await.is_ok() {
            let Some(cues) = cues.borrow_and_update().clone() else {
                continue;
            };
            stage.read(Read::Cues {
                book: cues.book,
                sheet: cues.sheet,
                complete: cues.complete,
            });
        }
    });
    let mut status = analysis.status(Subject::Music);
    tauri::async_runtime::spawn(async move {
        while status.changed().await.is_ok() {
            match *status.borrow_and_update() {
                Status::Working { .. } | Status::Waiting { .. } => session.music_heard(),
                Status::Complete => session.music_changed(),
                _ => {}
            }
        }
    });
}

/// Scans the folders each time that somebody asks. Only one scan runs at a time.
struct Scanner {
    library: Library,
    session: Session,
    analysis: Analysis,
    status: watch::Sender<ScanStatus>,
    wanted: Arc<Notify>,
    #[cfg(mobile)]
    phone: crate::phone::Phone,
}

impl Scanner {
    async fn run(self) {
        // A stopped scan can already have found music that the next one does not tell again.
        let mut has_changed = false;
        loop {
            self.wanted.notified().await;
            // It runs after each change of the folders.
            #[cfg(mobile)]
            if let Err(error) = self.phone.keep_folders(&self.library).await {
                eprintln!("The app keeps the access to an old folder: {error:?}");
            }
            self.status
                .send_replace(ScanStatus::Scanning { done: 0, total: 0 });
            let progress = |ScanProgress { done, total }| {
                self.status
                    .send_replace(ScanStatus::Scanning { done, total });
                // The first files can play before the scan ends.
                self.session.music_heard();
            };
            let status = match self.library.scan_music(progress).await {
                Ok(scan) => {
                    has_changed |= scan.changed;
                    // A change of the folders stopped it, and also asked for a new one.
                    if !scan.complete {
                        continue;
                    }
                    if std::mem::take(&mut has_changed) {
                        self.session.music_changed();
                        crate::analysis::or_log(self.analysis.new_music());
                    }
                    ScanStatus::Idle
                }
                Err(error) => ScanStatus::Failed {
                    detail: error.to_string(),
                },
            };
            self.status.send_replace(status);
        }
    }
}

/// A folder with music.
#[derive(Debug, Serialize)]
pub struct FolderView {
    id: i64,
    path: String,
}

/// A file that the app cannot play.
#[derive(Debug, Serialize)]
pub struct FailedView {
    path: String,
    problem: FileProblem,
}

/// All that the page of the music shows above the tracks.
#[derive(Debug, Serialize)]
pub struct MusicOverview {
    folders: Vec<FolderView>,
    count: MusicCount,
    failed: Vec<FailedView>,
}

/// A track in the list.
#[derive(Debug, Serialize)]
pub struct TrackEntry {
    id: TrackId,
    title: String,
    artist: Option<String>,
    album: Option<String>,
    number: Option<u32>,
    vocals: Option<Vocals>,
    tags_from: Option<TagsFrom>,
    blocked: bool,
}

/// What the person does with the player.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "action", content = "value")]
pub enum Control {
    /// Turns the music on or off.
    Music(bool),
    /// Pauses the track.
    Pause,
    /// Continues.
    Resume,
    /// Asks for another track.
    Skip,
    /// Changes the volume, from 0 to 1.
    Volume(f32),
    /// Chooses the players.
    Sources(BTreeSet<SourceKind>),
    /// Plays this track now.
    Listen(TrackId),
}

/// The path as the person knows it.
#[cfg(desktop)]
fn shown(path: &Path) -> String {
    path.display().to_string()
}

/// The path as the person knows it.
#[cfg(mobile)]
fn shown(path: &Path) -> String {
    shown_on_phone(path)
}

/// A folder of a phone starts with the name of its storage. The person never sees the name of the
/// one inside of the phone.
#[cfg(any(mobile, test))]
fn shown_on_phone(path: &Path) -> String {
    let whole = path.to_string_lossy();
    let inside = whole.strip_prefix('/').unwrap_or(&whole);
    match inside.strip_prefix("primary") {
        Some("") => "/".to_owned(),
        Some(folder) if folder.starts_with('/') => folder[1..].to_owned(),
        _ => inside.to_owned(),
    }
}

/// The folders, and how much of the music works.
#[tauri::command]
pub async fn music_overview(app: State<'_, App>) -> Result<MusicOverview, AppError> {
    let folders = app.library.music_folders().await?;
    let failed = app.library.failed_music().await?;
    Ok(MusicOverview {
        folders: folders
            .into_iter()
            .map(|folder| FolderView {
                id: folder.id,
                path: shown(&folder.path),
            })
            .collect(),
        count: app.library.music_count().await?,
        failed: failed
            .into_iter()
            .map(|file| FailedView {
                path: shown(&file.path),
                problem: file.problem,
            })
            .collect(),
    })
}

/// Lets the person choose a folder with music. Says whether they chose one.
#[tauri::command]
pub async fn choose_music_folder(handle: AppHandle, app: State<'_, App>) -> Result<bool, AppError> {
    #[cfg(mobile)]
    let _choosing = crate::phone::phone(&handle).choose().await;
    let Some(folder) = pick_folder(&handle).await? else {
        return Ok(false);
    };
    app.library.add_music_folder(&folder).await?;
    app.music.scan_wanted.notify_one();
    Ok(true)
}

/// Asks for a folder with the window of the system.
#[cfg(desktop)]
async fn pick_folder(handle: &AppHandle) -> Result<Option<PathBuf>, AppError> {
    let (send, receive) = oneshot::channel();
    handle.dialog().file().pick_folder(move |folder| {
        // The receiver only goes away when the app closes.
        let _ = send.send(folder);
    });
    let folder = receive
        .await
        .map_err(|error| AppError::new(ErrorCode::Internal, error))?;
    Ok(folder.and_then(|folder| folder.into_path().ok()))
}

/// Asks for a folder with the window of the system.
#[cfg(mobile)]
async fn pick_folder(handle: &AppHandle) -> Result<Option<PathBuf>, AppError> {
    crate::phone::phone(handle).pick_folder().await
}

/// Forgets a folder. Its files stay as they are.
#[tauri::command]
pub async fn remove_music_folder(app: State<'_, App>, id: i64) -> Result<(), AppError> {
    app.library.remove_music_folder(id).await?;
    app.music.scan_wanted.notify_one();
    app.music.session.music_changed();
    crate::analysis::or_log(app.analysis.new_music());
    Ok(())
}

/// Looks for files that changed.
#[tauri::command]
pub fn scan_music(app: State<'_, App>) {
    app.music.scan_wanted.notify_one();
}

/// What the scan does now.
#[tauri::command]
pub fn scan_status(app: State<'_, App>) -> ScanStatus {
    app.music.scan.borrow().clone()
}

/// The tracks with a file on this device.
#[tauri::command(async)]
pub fn list_tracks(app: State<'_, App>) -> Vec<TrackEntry> {
    let pool = Arc::clone(&app.music.session.pool().borrow());
    pool.tracks()
        .filter(|track| {
            let mut sources = track.track.sources.iter();
            sources.any(|source| matches!(source, Source::File(_)))
        })
        .map(|track| TrackEntry {
            id: track.track.id.clone(),
            title: track.title.clone(),
            artist: track.artist.clone(),
            album: track.album.clone(),
            number: track.number,
            vocals: track.track.vocals,
            tags_from: track.tags_from,
            blocked: track.said.blocked,
        })
        .collect()
}

/// The tracks that the person never wants to hear, also the ones without a file.
#[tauri::command(async)]
pub fn list_blocked(app: State<'_, App>) -> Vec<NamedTrack> {
    let pool = Arc::clone(&app.music.session.pool().borrow());
    let mut blocked: Vec<_> = pool.tracks().filter(|track| track.said.blocked).collect();
    blocked.sort_by_cached_key(|track| track.title.to_lowercase());
    blocked.into_iter().map(NamedTrack::from).collect()
}

/// The tags of some tracks, together.
#[tauri::command(async)]
pub fn track_tags(app: State<'_, App>, tracks: Vec<TrackId>) -> TagsSummary {
    let pool = Arc::clone(&app.music.session.pool().borrow());
    let tracks: Vec<_> = tracks.iter().filter_map(|id| pool.track(id)).collect();
    TagsSummary::of(&tracks)
}

/// Every ID of some tracks. The same track can have an ID in the catalog and another one on this
/// device. A later catalog can lose the first one, so a correction is about both.
fn every_id(pool: &Pool, tracks: Vec<TrackId>) -> Vec<TrackId> {
    tracks
        .into_iter()
        .flat_map(|id| match pool.track(&id) {
            Some(track) => {
                let ids = std::iter::once(&track.track.id).chain(&track.also);
                ids.cloned().collect()
            }
            // The pool does not have a new track yet.
            None => vec![id],
        })
        .collect()
}

/// Changes what the person says about some tracks.
#[tauri::command]
pub async fn correct_tracks(
    app: State<'_, App>,
    tracks: Vec<TrackId>,
    corrections: Vec<Correction>,
) -> Result<(), AppError> {
    let pool = Arc::clone(&app.music.session.pool().borrow());
    let every = every_id(&pool, tracks);
    app.library.correct_tracks(&every, &corrections).await?;
    app.music.session.music_changed();
    Ok(())
}

/// What plays now, and where.
#[tauri::command]
pub fn player_view(app: State<'_, App>) -> StageView {
    app.music.stage.view().borrow().clone()
}

/// Uses the player.
#[tauri::command]
pub fn control_player(app: State<'_, App>, control: Control) {
    let press = match control {
        Control::Music(on) => Press::Music(on),
        Control::Pause => Press::Pause,
        Control::Resume => Press::Resume,
        Control::Skip => Press::Skip,
        Control::Volume(volume) => Press::Volume(volume),
        Control::Sources(wanted) => Press::Sources(wanted),
        Control::Listen(track) => return app.music.stage.listen(track),
    };
    app.music.stage.press(press);
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test stops at the first surprise")]

    use super::*;

    #[test]
    fn a_track_that_the_player_does_not_know_yet_keeps_its_correction() {
        let id: TrackId = "000000000001".to_owned().try_into().unwrap();
        assert_eq!(every_id(&Pool::default(), vec![id.clone()]), [id]);
    }

    #[test]
    fn a_folder_of_a_phone_has_the_name_that_the_person_knows() {
        let shown = |path| shown_on_phone(Path::new(path));
        assert_eq!(shown("/primary/Music/Albums"), "Music/Albums");
        assert_eq!(shown("/primary"), "/");
        assert_eq!(shown("/primary2/Music"), "primary2/Music");
        assert_eq!(shown("/1A2B-3C4D/Music"), "1A2B-3C4D/Music");
    }
}
