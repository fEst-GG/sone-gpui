use std::sync::Arc;

use sone_services::tray::{TrayHost, TrayIcon};
use tauri::{Emitter, Manager};

pub use sone_services::tray::TrayHandle;

struct TauriTrayHost(tauri::AppHandle);

impl TrayHost for TauriTrayHost {
    fn show(&self) {
        restore_window(&self.0);
    }

    fn toggle_play(&self) {
        self.0.emit("tray:toggle-play", ()).ok();
    }

    fn next_track(&self) {
        self.0.emit("tray:next-track", ()).ok();
    }

    fn previous_track(&self) {
        self.0.emit("tray:prev-track", ()).ok();
    }

    fn quit(&self) {
        self.0.exit(0);
    }
}

pub(crate) fn restore_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();

        // Wayland GTK CSD workaround: after hide()+show(), GTK client-side
        // decoration hit-test regions go stale — buttons render but ignore
        // pointer events.  Toggling decorations forces GTK to recalculate.
        //
        // Only relevant when native chrome is active (the escape-hatch path).
        // The custom React titlebar isn't subject to this hit-test staleness,
        // so we skip the flicker entirely in the default case.
        //
        // Per tauri-apps/tauri#11856 the bug reproduces on KDE Wayland too,
        // so no desktop-specific skip.
        if std::env::var("WAYLAND_DISPLAY").is_ok() {
            let state = app.state::<crate::AppState>();
            let wants = state
                .decorations
                .load(std::sync::atomic::Ordering::Relaxed);
            if wants {
                let _ = window.set_decorations(false);
                let _ = window.set_decorations(true);
            }
        }
    }
}

/// Spawn the ksni tray on the tokio runtime. Non-blocking — registers the
/// tray handle in Tauri state once the D-Bus connection is established.
/// If it fails, logs a warning and disables minimize-to-tray.
pub fn setup(app: &tauri::App) {
    let icon = match TrayIcon::from_png(include_bytes!("../icons/icon.png")) {
        Ok(icon) => icon,
        Err(e) => {
            log::warn!("Failed to decode tray icon: {e}");
            return;
        }
    };
    let host = Arc::new(TauriTrayHost(app.handle().clone()));
    let app_handle = app.handle().clone();
    tauri::async_runtime::spawn(async move {
        match sone_services::tray::spawn(host, icon).await {
            Ok(handle) => {
                app_handle.manage(handle);
                log::info!("ksni tray icon registered");
            }
            Err(e) => {
                log::warn!("Failed to create ksni tray: {e}");
                let state = app_handle.state::<crate::AppState>();
                state
                    .minimize_to_tray
                    .store(false, std::sync::atomic::Ordering::Relaxed);
            }
        }
    });
}
