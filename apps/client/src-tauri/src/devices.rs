//! The other devices of the person, and where the music plays.

use std::collections::BTreeSet;
use std::net::{AddrParseError, IpAddr, SocketAddr};

use readsonance_book::Locator;
use readsonance_library::{BookId, DeviceId, Library, LibraryError, Original};
use readsonance_sync::{Calls, Devices, Event, Options, PORT, SyncError, View};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::mpsc::UnboundedReceiver;

use crate::analysis::or_log;
use crate::books::{AddedFile, BOOKS_ADDED, book_id};
use crate::error::{AppError, ErrorCode};
use crate::music::send_changes;
use crate::state::App;

/// The event with a new [`View`] of the devices.
const CHANGED: &str = "devices-changed";
/// The event with the books that changed on another device.
const BOOKS_CHANGED: &str = "books-changed";
/// The file with the key of this device, in the local data folder of the app. The system does not
/// copy that folder to other computers.
const KEY: &str = "device.key";
/// The name of a device when the system does not say one.
const NAMELESS: &str = "Readsonance";
/// A person types a code of 16 characters and maybe spaces, and a camera reads a longer one.
const MOST_CODE_BYTES: usize = 1024;

/// A place of the person on another device.
#[derive(Clone, Debug, Serialize)]
pub struct PlaceElsewhere {
    /// The name of the device, if the person still has it.
    device: Option<String>,
    place: Locator,
}

/// Starts to talk with the other devices. The app works alone when that is not possible.
pub async fn start(
    tauri: &AppHandle,
    library: Library,
) -> Result<(Devices, UnboundedReceiver<Event>, Calls), Box<dyn std::error::Error>> {
    let folder = tauri.path().app_local_data_dir()?;
    std::fs::create_dir_all(&folder)?;
    let name = system_name().unwrap_or_else(|| NAMELESS.to_owned());
    let started = Devices::start(library, &folder.join(KEY), &name, Options::default()).await;
    let started = started.unwrap_or_else(|error| {
        eprintln!("The other devices are off: {error}");
        Devices::off(&name)
    });
    send_changes(tauri.clone(), started.0.view(), CHANGED, View::clone);
    Ok(started)
}

/// The name that the person gave to this computer.
#[cfg(target_os = "linux")]
fn system_name() -> Option<String> {
    let name = std::fs::read_to_string("/proc/sys/kernel/hostname").ok()?;
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

/// The name that the person gave to this computer.
#[cfg(windows)]
fn system_name() -> Option<String> {
    std::env::var("COMPUTERNAME").ok()
}

/// The name that the person gave to this phone. `MainActivity.kt` puts it there before this code
/// starts.
#[cfg(target_os = "android")]
fn system_name() -> Option<String> {
    std::env::var("READSONANCE_DEVICE").ok()
}

/// This system does not say its name.
#[cfg(not(any(target_os = "linux", target_os = "android", windows)))]
const fn system_name() -> Option<String> {
    None
}

/// Follows what the other devices change here.
pub fn follow(tauri: &AppHandle, mut events: UnboundedReceiver<Event>) {
    let tauri = tauri.clone();
    tauri::async_runtime::spawn(async move {
        while let Some(event) = events.recv().await {
            let app = tauri.state::<App>();
            let books = match event {
                Event::Changed(merged) => {
                    delete_removed(&app).await;
                    merged.books
                }
                Event::Sheets(books) => {
                    if let Err(error) = use_new_sheet(&app, &books).await {
                        eprintln!("The scenes of another device are not used: {error}");
                    }
                    continue;
                }
                Event::Arrived(book) => {
                    // The person can remove it on another device while it comes.
                    delete_removed(&app).await;
                    BTreeSet::from([book])
                }
                Event::Original(original) => {
                    convert_arrived(&tauri, original);
                    continue;
                }
            };
            if let Err(error) = tauri.emit(BOOKS_CHANGED, books) {
                eprintln!("The window did not get an event: {error}");
            }
        }
    });
}

/// Converts a book that arrived. The other events do not wait for it.
fn convert_arrived(tauri: &AppHandle, original: Original) {
    let tauri = tauri.clone();
    tauri::async_runtime::spawn(async move {
        let app = tauri.state::<App>();
        let (book, name) = (original.book.clone(), original.name.clone());
        let converted = app
            .converter
            .convert(&tauri, &app.library, &name, original)
            .await;
        // After a stop, the person can try again without another download.
        if converted
            .as_ref()
            .map_or_else(AppError::is_of_file, |_| true)
            && let Err(error) = app.library.forget_arrival(&book)
        {
            eprintln!("The file that arrived is still here: {error}");
        }
        delete_removed(&app).await;
        let told = match converted {
            Ok(_) => tauri.emit(BOOKS_CHANGED, [book]),
            Err(error) => tauri.emit(BOOKS_ADDED, [AddedFile::failed(name, error)]),
        };
        if let Err(error) = told {
            eprintln!("The window did not get an event: {error}");
        }
    });
}

/// Deletes the files of the books that the person removed on another device. The open one waits
/// until the next time.
pub async fn delete_removed(app: &App) {
    let open = app.open_book();
    if let Err(error) = app.library.delete_removed(open.as_ref()).await {
        eprintln!("The files of removed books are still here: {error}");
    }
}

/// Stops the analysis of the open book here when another device sent its result.
async fn use_new_sheet(app: &App, books: &[BookId]) -> Result<(), LibraryError> {
    let Some(book) = app.open_book().filter(|book| books.contains(book)) else {
        return Ok(());
    };
    let place = own_place(&app.library, &book).await?;
    if app.open_book().as_ref() == Some(&book) {
        or_log(app.analysis.open(book, place));
    }
    Ok(())
}

/// The last place on this device.
pub async fn own_place(library: &Library, book: &BookId) -> Result<Option<Locator>, LibraryError> {
    let positions = library.positions(book).await?;
    let mut own = positions
        .into_iter()
        .filter(|position| position.device == *library.device());
    Ok(own.next().map(|position| position.locator))
}

/// Where the person read last on another device, if it is after a place.
pub async fn elsewhere(
    app: &App,
    book: &BookId,
    after: Option<&Locator>,
) -> Result<Option<PlaceElsewhere>, LibraryError> {
    let position = app.library.place_elsewhere(book, after).await?;
    Ok(position.map(|position| {
        let view = app.devices.view();
        let devices = &view.borrow().devices;
        let device = devices.iter().find(|device| device.id == position.device);
        PlaceElsewhere {
            device: device.map(|device| device.name.clone()),
            place: position.locator,
        }
    }))
}

/// Reads an ID that comes from the interface.
fn device_id(text: String) -> Result<DeviceId, AppError> {
    DeviceId::try_from(text).map_err(|_| AppError::new(ErrorCode::Request, "the ID is not valid"))
}

/// The devices of the person.
#[tauri::command]
pub fn devices_view(app: State<'_, App>) -> View {
    app.devices.view().borrow().clone()
}

/// Reads an address that the person typed. The port is only there when it is not the usual one.
fn read_address(text: &str) -> Result<SocketAddr, AppError> {
    let text = text.trim();
    let address = text.parse().or_else(|_| {
        let ip: IpAddr = text.parse()?;
        Ok::<_, AddrParseError>(SocketAddr::new(ip, PORT))
    });
    address.map_err(|error| AppError::new(ErrorCode::Address, error))
}

/// Shows a code to pair another device.
#[tauri::command]
pub fn invite_device(app: State<'_, App>) {
    app.devices.invite();
}

/// Hides the code.
#[tauri::command]
pub fn stop_inviting(app: State<'_, App>) {
    app.devices.stop_inviting();
}

/// Pairs with the device that shows a code. The person can add the address of the device.
#[tauri::command]
pub fn pair_device(
    app: State<'_, App>,
    code: String,
    address: Option<String>,
) -> Result<(), AppError> {
    if code.len() > MOST_CODE_BYTES {
        return Err(AppError::new(ErrorCode::Request, "the code is too long"));
    }
    let address = address.as_deref().map(read_address).transpose()?;
    app.devices.pair(&code, address);
    Ok(())
}

/// Stops trusting a device.
#[tauri::command]
pub fn remove_device(app: State<'_, App>, id: String) -> Result<(), AppError> {
    app.devices.remove(device_id(id)?);
    Ok(())
}

/// Gives this device another name.
#[tauri::command]
pub fn rename_device(app: State<'_, App>, name: String) {
    app.devices.rename(&name);
}

/// Exchanges with every device now.
#[tauri::command]
pub fn look_for_devices(app: State<'_, App>) {
    app.devices.look();
}

/// Brings a book from another device.
#[tauri::command]
pub fn fetch_book(app: State<'_, App>, id: String) -> Result<(), AppError> {
    app.devices.fetch(book_id(id)?);
    Ok(())
}

/// Stops bringing a book.
#[tauri::command]
pub fn stop_fetching(app: State<'_, App>, id: String) -> Result<(), AppError> {
    app.devices.stop_fetching(book_id(id)?);
    Ok(())
}

/// Where the person read last on another device, if it is after `end`, the last place on the
/// screen.
#[tauri::command]
pub async fn place_elsewhere(
    app: State<'_, App>,
    id: String,
    end: Locator,
) -> Result<Option<PlaceElsewhere>, AppError> {
    Ok(elsewhere(&app, &book_id(id)?, Some(&end)).await?)
}

/// Plays the music on another device. `replaces` says that the person knows that it plays for
/// another one.
#[tauri::command]
pub fn play_on(app: State<'_, App>, id: String, replaces: bool) -> Result<(), AppError> {
    Ok(app.music.stage.play_on(device_id(id)?, replaces)?)
}

/// Plays the music on this device again.
#[tauri::command]
pub fn play_here(app: State<'_, App>) {
    app.music.stage.play_here();
}

/// Forgets why the music does not play on the other device.
#[tauri::command]
pub fn dismiss_notice(app: State<'_, App>) {
    app.music.stage.dismiss();
}

impl From<SyncError> for AppError {
    fn from(error: SyncError) -> Self {
        Self::new(ErrorCode::Internal, error)
    }
}
