use std::path::Path;
use std::sync::{Mutex, OnceLock};

use ort::environment::Environment;
use ort::session::Session;
use ort::session::builder::GraphOptimizationLevel;

use crate::ModelError;

/// A process has one environment, and it lives until the end.
static ENVIRONMENT: OnceLock<Environment> = OnceLock::new();
static LOADING: Mutex<()> = Mutex::new(());

/// Loads the ONNX Runtime library. More calls after a success do nothing.
///
/// # Errors
///
/// The library is missing or not compatible.
pub fn load_runtime(library: &Path) -> Result<(), ModelError> {
    let _guard = LOADING
        .lock()
        .map_err(|error| ModelError::Runtime(error.to_string()))?;
    if ENVIRONMENT.get().is_none() {
        let environment = ort::init_from(library)
            .map_err(|error| ModelError::Runtime(error.to_string()))?
            // The official packages for Windows can send usage data.
            .with_telemetry(false)
            .build()?;
        ENVIRONMENT.get_or_init(|| environment);
    }
    Ok(())
}

/// Opens a model for the processor, with a fixed number of threads.
pub(crate) fn open(model: &Path, threads: usize) -> Result<Session, ModelError> {
    let environment = ENVIRONMENT
        .get()
        .ok_or_else(|| ModelError::Runtime("the library is not loaded".to_owned()))?;
    let build = || -> ort::Result<Session> {
        Session::builder(environment)?
            .with_optimization_level(GraphOptimizationLevel::Level3)?
            .with_intra_threads(threads)?
            // Threads that wait must not use the processor.
            .with_intra_op_spinning(false)?
            // Texts have many lengths, and a plan of the memory for each one stays.
            .with_memory_pattern(false)?
            .commit_from_file(model)
    };
    build().map_err(ModelError::from)
}
