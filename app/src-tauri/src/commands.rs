//! Tauri commands. Each has typed request/response structs; ts-rs exports
//! them to `ui/src/bindings` during `cargo test` so the UI can't drift.

use serde::Serialize;
use tauri::State;
use ts_rs::TS;

use crate::AppState;

/// Basic facts about this installation, shown on the start screen.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AppInfo {
    pub version: String,
    pub data_dir: String,
    #[ts(type = "number")]
    pub schema_version: i64,
}

/// Error type returned to the UI: a plain message.
#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CommandError {
    pub message: String,
}

impl<E: std::fmt::Display> From<E> for CommandError {
    fn from(err: E) -> Self {
        Self {
            message: err.to_string(),
        }
    }
}

#[tauri::command]
pub fn app_info(state: State<'_, AppState>) -> Result<AppInfo, CommandError> {
    let store = state.store.lock().map_err(|_| "database lock poisoned")?;
    Ok(AppInfo {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        data_dir: state.data_dir.display().to_string(),
        schema_version: store.schema_version()?,
    })
}
