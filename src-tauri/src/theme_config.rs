//! External theme configuration — `<config_sone_dir>/theme.json`.
//!
//! File shape:
//! ```json
//! {
//!     "version": 1,
//!     "preset": "custom",
//!     "custom": { "accent": "#3B82F6", "background": "#0E1118" }
//! }
//! ```

use sone_core::theme_file::ThemeFile;
use sone_core::theme_watch::{watch_theme_file, ThemeSync, WatchGuard};
use std::path::PathBuf;
use std::sync::Arc;

use std::fs;

fn config_sone_dir() -> Result<PathBuf, String> {
    let dir = dirs::config_dir()
        .ok_or_else(|| "config directory is unresolvable".to_string())?
        .join("sone");
    fs::create_dir_all(&dir).map_err(|e| format!("failed to create {dir:?}: {e}"))?;
    Ok(dir)
}

// ---------------------------------------------------------------------------
// Tauri commands
// ---------------------------------------------------------------------------

static SYNC: std::sync::LazyLock<Arc<ThemeSync>> =
    std::sync::LazyLock::new(|| Arc::new(ThemeSync::new()));

#[tauri::command]
pub fn theme_file_get() -> Result<Option<ThemeFile>, String> {
    SYNC.read(&config_sone_dir()?.join("theme.json"))
}

#[tauri::command]
pub fn theme_file_set(file: ThemeFile) -> Result<(), String> {
    SYNC.write(&config_sone_dir()?.join("theme.json"), &file)
}

/// Emitted to the frontend when `theme.json` changes on disk.
pub const THEME_FILE_CHANGED_EVENT: &str = "theme-file-changed";

/// Holds the watcher for the process lifetime in the app state.
pub struct ThemeWatcher(#[allow(dead_code)] std::sync::Mutex<WatchGuard>);

/// Non-fatal: on failure the app keeps working and only stops noticing external edits.
pub fn spawn_theme_watcher(app: tauri::AppHandle) {
    let dir = match config_sone_dir() {
        Ok(d) => d,
        Err(e) => {
            log::warn!("theme: not watching theme.json: {e}");
            return;
        }
    };
    let path = dir.join("theme.json");
    let emitter = app.clone();
    let on_change = move |file: Option<ThemeFile>| {
        let _ = tauri::Emitter::emit(&emitter, THEME_FILE_CHANGED_EVENT, file);
    };
    match watch_theme_file(SYNC.clone(), path.clone(), on_change) {
        Ok(guard) => {
            log::info!("theme: watching {path:?} for external changes");
            tauri::Manager::manage(&app, ThemeWatcher(std::sync::Mutex::new(guard)));
        }
        Err(e) => log::warn!("theme: {e}"),
    }
}
