//! Whether a model can work: the choice of the person, its files, and its last problem.

use std::sync::Arc;

use readsonance_library::Library;
use readsonance_models::ModelError;
use serde::Serialize;

use crate::{AnalysisError, Model};

/// What one of the analyses does now.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum Status {
    /// There is nothing to analyze.
    Idle,
    /// The model is not on the device, and the person must decide.
    NeedsModel {
        /// Size of the download.
        bytes: u64,
        /// The person already said no, so the app does not ask again.
        declined: bool,
    },
    /// The model is on its way.
    Downloading {
        /// Bytes on the device.
        done: u64,
        /// Bytes of all files.
        total: u64,
    },
    /// It works.
    Working {
        /// The part that is done, from 0 to 1.
        done: f32,
    },
    /// It continues after the other analysis.
    Waiting {
        /// The part that is done, from 0 to 1.
        done: f32,
    },
    /// The person stopped it.
    Stopped,
    /// Everything is analyzed.
    Complete,
    /// It cannot continue until the person tries again.
    Failed {
        /// The kind of problem.
        problem: Problem,
        /// The technical reason.
        detail: String,
    },
}

/// What stopped an analysis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Problem {
    /// The model cannot be downloaded.
    Download,
    /// A file cannot be read or written.
    Disk,
    /// The model does not work on this device.
    Model,
    /// The book, or the list of the music, cannot be read.
    Content,
}

/// What an analysis with work can do.
pub(crate) enum Gate {
    /// Nothing, until the person decides.
    Closed(Status),
    /// Get the model.
    Download,
    /// Work.
    Open,
}

/// A model and what the person decided about it.
pub(crate) struct Access<M> {
    pub(crate) model: Arc<M>,
    /// The name of the choice in the library.
    choice: &'static str,
    /// The choice, or `None` before the first one.
    wanted: Option<bool>,
    /// The last problem, until the person tries again.
    failure: Option<(Problem, String)>,
}

impl<M: Model> Access<M> {
    pub(crate) fn new(model: M, choice: &'static str) -> Self {
        Self {
            model: Arc::new(model),
            choice,
            wanted: None,
            failure: None,
        }
    }

    /// Reads the choice of the person.
    pub(crate) async fn load(&mut self, library: &Library) {
        match library.preference(self.choice).await {
            Ok(wanted) => self.wanted = wanted,
            Err(error) => self.fail(&error.into()),
        }
    }

    pub(crate) fn gate(&self) -> Gate {
        if let Some((problem, detail)) = &self.failure {
            return Gate::Closed(Status::Failed {
                problem: *problem,
                detail: detail.clone(),
            });
        }
        match (self.model.is_installed(), self.wanted) {
            (true, Some(false)) => Gate::Closed(Status::Stopped),
            (true, _) => Gate::Open,
            (false, Some(true)) => Gate::Download,
            (false, wanted) => Gate::Closed(Status::NeedsModel {
                bytes: self.model.bytes(),
                declined: wanted == Some(false),
            }),
        }
    }

    /// Stores the choice of the person. A yes is also another try.
    pub(crate) async fn choose(
        &mut self,
        wanted: bool,
        library: &Library,
    ) -> Result<(), AnalysisError> {
        if wanted {
            self.failure = None;
        }
        self.wanted = Some(wanted);
        Ok(library.set_preference(self.choice, &wanted).await?)
    }

    /// Forgets the problem of other content.
    pub(crate) fn forget_failure(&mut self) {
        self.failure = None;
    }

    pub(crate) fn fail(&mut self, error: &AnalysisError) {
        let problem = match error {
            AnalysisError::Network(_)
            | AnalysisError::Answer(_)
            | AnalysisError::Certificates
            | AnalysisError::Damaged => Problem::Download,
            AnalysisError::Io { .. } => Problem::Disk,
            AnalysisError::Model(_) => Problem::Model,
            AnalysisError::Library(_) | AnalysisError::Gone => Problem::Content,
        };
        let mut detail = error.to_string();
        if matches!(error, AnalysisError::Model(ModelError::Hash { .. })) {
            // The next try downloads it again.
            if let Err(error) = self.model.remove() {
                detail = format!("{detail}, and {error}");
            }
        }
        self.failure = Some((problem, detail));
    }
}
