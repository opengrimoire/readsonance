//! Conversions of files of other formats to EPUB.
//!
//! The converters are web code. They run in a frame of the window that has no commands, no network
//! and no access to the app. This side owns the state: it gives the interface one file at a time,
//! keeps the parts that come back, and tells whoever added the file how it ended.

use std::borrow::Cow;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use readsonance_book::{Format, Outline};
use readsonance_library::{Added, Conversion, Library, Original, Warning};
use serde::{Deserialize, Serialize};
use tauri::http::{Request, Response as Answer, StatusCode, header};
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, State, UriSchemeContext, Wry};
use tokio::sync::{Mutex, oneshot};

use crate::error::{AppError, ErrorCode};
use crate::state::App;

/// The scheme of the page of the converters.
pub const SCHEME: &str = "converter";
/// The folder of that page in the files of the interface.
const FOLDER: &str = "converter";
/// The page itself. The only other file is its script.
const PAGE: &str = "/index.html";
/// The event with the conversion that runs, or nothing.
const CONVERSION_CHANGED: &str = "conversion-changed";

/// A conversion, for the interface.
#[derive(Clone, Debug, Serialize)]
pub struct ConversionView {
    /// Its number. It never comes twice.
    job: u32,
    /// The name of the file.
    name: String,
    format: Format,
}

/// Why the interface gave up.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Failure {
    /// The person stopped it.
    Stopped,
    /// The file is damaged, or it is not what it looks like.
    Damaged,
    /// The file has more than the app allows.
    TooLarge,
    /// The file needs a password.
    Password,
    /// The pages are only pictures.
    NoText,
    /// The converter itself failed.
    Internal,
}

impl From<Failure> for ErrorCode {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Stopped => Self::Stopped,
            Failure::Damaged => Self::NotABook,
            Failure::TooLarge => Self::TooLarge,
            Failure::Password => Self::Password,
            Failure::NoText => Self::NoText,
            Failure::Internal => Self::Internal,
        }
    }
}

/// What the interface made.
struct Made {
    conversion: Box<Conversion>,
    outline: Outline,
    converter: u32,
    warnings: Vec<Warning>,
}

/// How far a file is.
enum Step {
    /// The interface did not take it yet.
    Waiting(Original),
    /// Its parts arrive.
    Running(Box<Conversion>),
}

struct Job {
    view: ConversionView,
    step: Step,
    done: oneshot::Sender<Result<Made, AppError>>,
}

/// The owner of the conversions.
#[derive(Default)]
pub struct Converter {
    /// Who holds it has the turn. It keeps the last number.
    turn: Mutex<u32>,
    job: Mutex<Option<Job>>,
}

impl Converter {
    /// Converts a file and adds its book. Other files wait until it ends, and one of them can be the
    /// same.
    pub async fn convert(
        &self,
        tauri: &AppHandle,
        library: &Library,
        name: &str,
        original: Original,
    ) -> Result<(Added, Vec<Warning>), AppError> {
        let mut turn = self.turn.lock().await;
        if library.has_file(&original.book).await? {
            let added = Added {
                book: original.book.clone(),
                new: false,
            };
            return Ok((added, Vec::new()));
        }
        *turn += 1;
        let (done, made) = oneshot::channel();
        let view = ConversionView {
            job: *turn,
            name: name.to_owned(),
            format: original.format,
        };
        *self.job.lock().await = Some(Job {
            view: view.clone(),
            step: Step::Waiting(original),
            done,
        });
        tell(tauri, Some(&view));
        let made = match made.await {
            Ok(made) => made,
            Err(error) => Err(AppError::new(ErrorCode::Internal, error)),
        };
        let added = async {
            let made = made?;
            let warnings = made.warnings.clone();
            let added = library
                .finish_conversion(
                    *made.conversion,
                    made.outline,
                    made.converter,
                    made.warnings,
                )
                .await?;
            Ok((added, warnings))
        }
        .await;
        tell(tauri, None);
        added
    }

    /// The conversion that runs.
    async fn view(&self) -> Option<ConversionView> {
        let job = self.job.lock().await;
        job.as_ref().map(|job| job.view.clone())
    }

    /// Gives the content of the file, and starts its parts from zero.
    async fn begin(&self, library: &Library, number: u32) -> Result<Vec<u8>, AppError> {
        let mut slot = self.job.lock().await;
        let job = take(&mut slot, number)?;
        let original = match job.step {
            Step::Waiting(original) => original,
            Step::Running(conversion) => conversion.stop(),
        };
        let content = library.original_content(&original).await;
        let begun = content.and_then(|content| Ok((content, library.convert(original)?)));
        match begun {
            Ok((content, conversion)) => {
                *slot = Some(Job {
                    step: Step::Running(Box::new(conversion)),
                    ..job
                });
                Ok(content)
            }
            Err(error) => {
                let error = AppError::from(error);
                // Who added the file goes away only with the app.
                let _ = job.done.send(Err(error.clone()));
                Err(error)
            }
        }
    }

    /// Adds a part. A part that the book cannot have ends the conversion.
    async fn add(&self, number: u32, name: &str, content: &[u8]) -> Result<(), AppError> {
        let mut slot = self.job.lock().await;
        let added = match slot.as_mut() {
            Some(Job {
                view,
                step: Step::Running(conversion),
                ..
            }) if view.job == number => conversion.add(name, content),
            _ => return Err(over()),
        };
        added.map_err(|error| {
            let error = AppError::from(error);
            if let Some(job) = slot.take() {
                // Who added the file goes away only with the app.
                let _ = job.done.send(Err(error.clone()));
            }
            error
        })
    }

    /// Ends a conversion. The book then goes to the library.
    async fn end(
        &self,
        number: u32,
        outline: Outline,
        converter: u32,
        warnings: Vec<Warning>,
    ) -> Result<(), AppError> {
        let job = take(&mut *self.job.lock().await, number)?;
        let made = match job.step {
            Step::Running(conversion) => Ok(Made {
                conversion,
                outline,
                converter,
                warnings,
            }),
            Step::Waiting(_) => Err(AppError::new(ErrorCode::Internal, "nothing was converted")),
        };
        let _ = job.done.send(made);
        Ok(())
    }

    /// Ends a conversion without a book. It does nothing when this side ended it before, because then
    /// the person knows the reason already.
    async fn fail(&self, number: u32, failure: Failure, detail: String) {
        if let Ok(job) = take(&mut *self.job.lock().await, number) {
            let _ = job.done.send(Err(AppError::new(failure.into(), detail)));
        }
    }
}

/// Takes the job with a number. A late message of an older one does nothing.
fn take(slot: &mut Option<Job>, number: u32) -> Result<Job, AppError> {
    slot.take_if(|job| job.view.job == number).ok_or_else(over)
}

fn over() -> AppError {
    AppError::new(ErrorCode::Request, "the conversion is over")
}

fn tell(tauri: &AppHandle, view: Option<&ConversionView>) {
    if let Err(error) = tauri.emit(CONVERSION_CHANGED, view) {
        eprintln!("The window did not get an event: {error}");
    }
}

/// The conversion that runs, for a window that starts later than it.
#[tauri::command]
pub async fn conversion(app: State<'_, App>) -> Result<Option<ConversionView>, AppError> {
    Ok(app.converter.view().await)
}

/// The content of the file of a conversion. Its parts start from zero.
#[tauri::command]
pub async fn conversion_file(app: State<'_, App>, job: u32) -> Result<Response, AppError> {
    let content = app.converter.begin(&app.library, job).await?;
    Ok(Response::new(content))
}

/// Takes a part of the new book. The content is in Base64, because the web view of a phone sends
/// only text.
#[tauri::command]
pub async fn add_converted(
    app: State<'_, App>,
    job: u32,
    name: String,
    content: String,
) -> Result<(), AppError> {
    let content = STANDARD
        .decode(content)
        .map_err(|error| AppError::new(ErrorCode::Request, error))?;
    app.converter.add(job, &name, &content).await
}

/// Ends the conversion with the description of the book.
#[tauri::command]
pub async fn end_conversion(
    app: State<'_, App>,
    job: u32,
    outline: Outline,
    converter: u32,
    warnings: Vec<Warning>,
) -> Result<(), AppError> {
    app.converter.end(job, outline, converter, warnings).await
}

/// Ends the conversion without a book.
#[tauri::command]
pub async fn fail_conversion(
    app: State<'_, App>,
    job: u32,
    reason: Failure,
    detail: String,
) -> Result<(), AppError> {
    app.converter.fail(job, reason, detail).await;
    Ok(())
}

/// Gives the files of the page of the converters, which holds its own content policy.
pub fn serve(
    context: UriSchemeContext<'_, Wry>,
    request: Request<Vec<u8>>,
) -> Answer<Cow<'static, [u8]>> {
    let path = request.uri().path();
    // For a path that does not exist, the resolver gives the page of the app.
    let asset = context
        .app_handle()
        .asset_resolver()
        .get(format!("{FOLDER}{path}"))
        .filter(|asset| path == PAGE || asset.mime_type != "text/html");
    let mut answer = Answer::new(Cow::Borrowed(&[][..]));
    let kind = asset
        .as_ref()
        .and_then(|asset| header::HeaderValue::from_str(&asset.mime_type).ok());
    match (asset, kind) {
        (Some(asset), Some(kind)) => {
            answer.headers_mut().insert(header::CONTENT_TYPE, kind);
            *answer.body_mut() = Cow::Owned(asset.bytes);
        }
        _ => *answer.status_mut() = StatusCode::NOT_FOUND,
    }
    answer
}
