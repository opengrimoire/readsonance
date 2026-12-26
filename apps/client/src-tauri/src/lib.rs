//! The shell of the app. It passes commands and events between the interface and the crates,
//! which hold the logic.

mod analysis;
mod books;
mod characters;
#[cfg(any(mobile, test))]
mod controls;
mod devices;
mod error;
mod music;
#[cfg(mobile)]
mod phone;
mod reading;
mod resources;
mod scenes;
mod settings;
#[cfg(desktop)]
mod single;
mod state;
mod videos;
mod youtube;

use std::path::PathBuf;

use readsonance_book::Limits;
use readsonance_library::{Library, SystemTime};
use tauri::{DragDropEvent, Emitter, Manager, WebviewWindowBuilder, WindowEvent};

use crate::music::Music;
use crate::state::App;

/// The folder of the library inside the data folder of the app.
const LIBRARY: &str = "library";
/// The folder of the only running app inside the local data folder of the app.
#[cfg(desktop)]
const SINGLE: &str = "single";

/// The start of the app on a phone, where the system calls this library.
#[cfg(mobile)]
#[tauri::mobile_entry_point]
fn start() {
    if let Err(error) = run() {
        eprintln!("The app stopped: {error}");
    }
}

/// Starts the app and returns when it closes.
///
/// # Errors
///
/// The library cannot be opened, or the web view of the system cannot start.
pub fn run() -> Result<(), tauri::Error> {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init());
    #[cfg(mobile)]
    let builder = builder.plugin(phone::plugin());
    builder
        .setup(|tauri| {
            let folder = tauri.path().app_data_dir()?.join(LIBRARY);
            let file = std::env::args_os().nth(1).map(PathBuf::from);
            #[cfg(desktop)]
            let first = {
                let folder = tauri.path().app_local_data_dir()?.join(SINGLE);
                let first = single::begin(&folder, file.as_deref());
                match tauri::async_runtime::block_on(first)? {
                    Some(first) => first,
                    // The app that runs has the file now.
                    None => std::process::exit(0),
                }
            };
            let (library, opened_with) = tauri::async_runtime::block_on(async {
                std::fs::create_dir_all(&folder)?;
                let library = Library::open(&folder, Limits::default(), SystemTime).await?;
                let opened_with = match file {
                    Some(file) => Some(books::add_file(&library, &file).await),
                    None => None,
                };
                Ok::<_, Box<dyn std::error::Error>>((library, opened_with))
            })?;
            let analysis = analysis::start(tauri.handle(), library.clone())?;
            let handle = tauri.handle();
            let (app, events) = tauri::async_runtime::block_on(async {
                let (devices, events, calls) = devices::start(handle, library.clone()).await?;
                let around = devices.clone();
                let music = Music::start(handle, library.clone(), &analysis, around, calls).await?;
                let app = App::new(library, analysis, music, devices, opened_with);
                devices::delete_removed(&app).await;
                Ok::<_, Box<dyn std::error::Error>>((app, events))
            })?;
            tauri.manage(app);
            devices::follow(handle, events);
            #[cfg(desktop)]
            books::follow_starts(tauri.handle(), first);
            #[cfg(mobile)]
            phone::phone(handle).follow(handle.state::<App>().music.stage.clone());
            // The window comes last, because it uses all of this at once.
            for window in &tauri.config().app.windows {
                WebviewWindowBuilder::from_config(tauri.handle(), window)?.build()?;
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            let event = match event {
                WindowEvent::DragDrop(event) => event,
                // The person came back, maybe after they used another device.
                WindowEvent::Focused(true) => {
                    return window.state::<App>().devices.look();
                }
                _ => return,
            };
            let over = match event {
                DragDropEvent::Enter { .. } => true,
                DragDropEvent::Drop { paths, .. } => {
                    books::add_dropped(window.app_handle(), paths.clone());
                    false
                }
                DragDropEvent::Leave => false,
                _ => return,
            };
            if let Err(error) = window.emit(books::FILES_OVER, over) {
                eprintln!("The window did not get an event: {error}");
            }
        })
        .invoke_handler(tauri::generate_handler![
            books::list_books,
            books::books_elsewhere,
            books::choose_books,
            books::remove_book,
            books::book_cover,
            books::opened_with,
            analysis::analysis_status,
            analysis::resume_analysis,
            analysis::stop_analysis,
            reading::open_book,
            reading::close_book,
            reading::read_text,
            reading::read_file,
            reading::save_place,
            reading::choose_for_book,
            reading::resolve_place,
            reading::search_book,
            reading::open_link,
            devices::devices_view,
            devices::invite_device,
            devices::stop_inviting,
            devices::pair_device,
            devices::remove_device,
            devices::rename_device,
            devices::look_for_devices,
            devices::fetch_book,
            devices::stop_fetching,
            devices::place_elsewhere,
            devices::play_on,
            devices::play_here,
            devices::dismiss_notice,
            characters::book_characters,
            characters::character_tracks,
            scenes::book_scenes,
            scenes::scene_details,
            scenes::scene_tracks,
            music::music_overview,
            music::choose_music_folder,
            music::remove_music_folder,
            music::scan_music,
            music::scan_status,
            music::list_tracks,
            music::list_blocked,
            music::track_tags,
            music::correct_tracks,
            music::player_view,
            music::control_player,
            videos::list_videos,
            videos::add_videos,
            videos::rename_video,
            videos::remove_video,
            videos::set_twin,
            youtube::youtube_overview,
            youtube::choose_browser,
            youtube::start_youtube,
            youtube::show_extension,
            settings::read_setting,
            settings::save_setting,
            #[cfg(mobile)]
            phone::paint_bars,
            #[cfg(mobile)]
            phone::leave_app,
        ])
        .run(tauri::generate_context!())
}
