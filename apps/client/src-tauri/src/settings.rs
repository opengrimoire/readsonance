//! Choices about this device, such as the size of the text.
//!
//! Only the interface knows what they mean, so it also checks them when it reads them.

use serde::Deserialize;
use serde_json::Value;
use tauri::State;

use crate::error::{AppError, ErrorCode};
use crate::state::App;

const MAX_BYTES: usize = 4096;

/// The groups of choices.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SettingName {
    /// How the text looks.
    Reading,
    /// The language and other choices of the interface.
    Interface,
}

impl SettingName {
    fn as_str(self) -> &'static str {
        match self {
            Self::Reading => "reading",
            Self::Interface => "interface",
        }
    }
}

/// Reads a group of choices.
#[tauri::command]
pub async fn read_setting(
    app: State<'_, App>,
    name: SettingName,
) -> Result<Option<Value>, AppError> {
    Ok(app.library.preference(name.as_str()).await?)
}

/// Stores a group of choices.
#[tauri::command]
pub async fn save_setting(
    app: State<'_, App>,
    name: SettingName,
    value: Value,
) -> Result<(), AppError> {
    if value.to_string().len() > MAX_BYTES {
        return Err(AppError::new(
            ErrorCode::Request,
            "the choices are too long",
        ));
    }
    Ok(app.library.set_preference(name.as_str(), &value).await?)
}
