//! Commands of the analysis of the open book.

use std::path::PathBuf;

use readsonance_analysis::{Analysis, AnalysisError, InstalledModel, Status};
use readsonance_library::Library;
use tauri::path::BaseDirectory;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::error::{AppError, ErrorCode};
use crate::state::App;

/// The event with a new [`Status`].
const CHANGED: &str = "analysis-changed";
/// The folder of the models inside the data folder of the app.
const MODELS: &str = "models";
/// The folder of the library that runs the models, in the resources of the app.
const RUNTIME: &str = "runtime";
#[cfg(windows)]
const RUNTIME_FILE: &str = "onnxruntime.dll";
#[cfg(not(windows))]
const RUNTIME_FILE: &str = "libonnxruntime.so";

/// Starts the analysis, and sends its changes to the window.
pub fn start(tauri: &AppHandle, library: Library) -> Result<Analysis, Box<dyn std::error::Error>> {
    let model = InstalledModel {
        runtime: runtime(tauri)?,
        folder: tauri.path().app_local_data_dir()?.join(MODELS),
    };
    let analysis = Analysis::start(library, model)?;
    let mut status = analysis.status();
    let window = tauri.clone();
    tauri::async_runtime::spawn(async move {
        while status.changed().await.is_ok() {
            let status = status.borrow_and_update().clone();
            if let Err(error) = window.emit(CHANGED, status) {
                eprintln!("The window did not get an event: {error}");
            }
        }
    });
    Ok(analysis)
}

/// Where the runtime of the models is. A build for development has no resources, so it uses the
/// folder of the source code.
fn runtime(tauri: &AppHandle) -> Result<PathBuf, tauri::Error> {
    let installed = tauri
        .path()
        .resolve(format!("{RUNTIME}/{RUNTIME_FILE}"), BaseDirectory::Resource)?;
    if cfg!(debug_assertions) && !installed.exists() {
        let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        return Ok(source.join(RUNTIME).join(RUNTIME_FILE));
    }
    Ok(installed)
}

/// What the analysis does now.
#[tauri::command]
pub fn analysis_status(app: State<'_, App>) -> Status {
    app.analysis.status().borrow().clone()
}

/// Continues the analysis. It downloads the model when it is missing.
#[tauri::command]
pub fn resume_analysis(app: State<'_, App>) -> Result<(), AppError> {
    Ok(app.analysis.resume()?)
}

/// Stops the analysis or the download until the person continues it.
#[tauri::command]
pub fn stop_analysis(app: State<'_, App>) -> Result<(), AppError> {
    Ok(app.analysis.stop()?)
}

impl From<AnalysisError> for AppError {
    fn from(error: AnalysisError) -> Self {
        Self::new(ErrorCode::Internal, error)
    }
}

/// Reading goes on when the analysis cannot follow the person.
pub fn or_log(result: Result<(), AnalysisError>) {
    if let Err(error) = result {
        eprintln!("The analysis does not follow the book: {error}");
    }
}
