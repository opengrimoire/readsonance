//! Commands of the analysis of the open book and of the music.

#[cfg(desktop)]
use std::path::Path;
#[cfg(mobile)]
use std::path::PathBuf;

use readsonance_analysis::{Analysis, AnalysisError, InstalledModel, Status, Subject};
use readsonance_library::Library;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::error::{AppError, ErrorCode};
#[cfg(desktop)]
use crate::resources::resource;
use crate::state::App;

/// The event with a new [`Status`] of one subject.
const CHANGED: &str = "analysis-changed";
/// The folder of the models inside the data folder of the app.
const MODELS: &str = "models";
/// The folder of the library that runs the models, in the resources of the app.
#[cfg(desktop)]
const RUNTIME: &str = "runtime";
#[cfg(windows)]
const RUNTIME_FILE: &str = "onnxruntime.dll";
#[cfg(not(windows))]
const RUNTIME_FILE: &str = "libonnxruntime.so";

/// What the window gets when one of the analyses changes.
#[derive(Clone, Serialize)]
struct Changed {
    subject: Subject,
    status: Status,
}

/// Starts the analysis, and sends its changes to the window.
pub fn start(tauri: &AppHandle, library: Library) -> Result<Analysis, Box<dyn std::error::Error>> {
    #[cfg(desktop)]
    let runtime = resource(tauri, Path::new(RUNTIME).join(RUNTIME_FILE))?;
    // The package of a phone has it next to the library of the app, and the system finds it by name.
    #[cfg(mobile)]
    let runtime = PathBuf::from(RUNTIME_FILE);
    let models = tauri.path().app_local_data_dir()?.join(MODELS);
    let analysis = Analysis::start(
        library,
        InstalledModel::text(runtime.clone(), models.clone()),
        InstalledModel::audio(runtime, models),
    )?;
    for subject in [Subject::Book, Subject::Music] {
        let mut status = analysis.status(subject);
        let window = tauri.clone();
        tauri::async_runtime::spawn(async move {
            while status.changed().await.is_ok() {
                let status = status.borrow_and_update().clone();
                if let Err(error) = window.emit(CHANGED, Changed { subject, status }) {
                    eprintln!("The window did not get an event: {error}");
                }
            }
        });
    }
    Ok(analysis)
}

/// What an analysis does now.
#[tauri::command]
pub fn analysis_status(app: State<'_, App>, subject: Subject) -> Status {
    app.analysis.status(subject).borrow().clone()
}

/// Continues an analysis. It downloads the model when it is missing.
#[tauri::command]
pub fn resume_analysis(app: State<'_, App>, subject: Subject) -> Result<(), AppError> {
    Ok(app.analysis.resume(subject)?)
}

/// Stops an analysis or the download until the person continues it.
#[tauri::command]
pub fn stop_analysis(app: State<'_, App>, subject: Subject) -> Result<(), AppError> {
    Ok(app.analysis.stop(subject)?)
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
