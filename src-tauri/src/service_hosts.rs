use async_trait::async_trait;
use gtk::glib::translate::ToGlibPtr;
use gtk::prelude::*;
use sone_services::idle_inhibit::{IdleWindow, WaylandHandles};
use sone_services::scrobble::AuthErrorNotifier;
use sone_services::tidal_report::TokenSource;
use tauri::{AppHandle, Emitter, Manager};

use crate::AppState;

pub struct TauriAuthErrorNotifier(pub AppHandle);

impl AuthErrorNotifier for TauriAuthErrorNotifier {
    fn notify_auth_error(&self, provider: &str) {
        let _ = self.0.emit("scrobble-auth-error", provider);
    }
}

pub struct TauriTokenSource(pub AppHandle);

#[async_trait]
impl TokenSource for TauriTokenSource {
    async fn token_snapshot(&self) -> Option<(String, String)> {
        let state = self.0.state::<AppState>();
        let client = state.tidal_client.lock().await;
        client
            .tokens()
            .map(|t| (t.access_token, client.client_id()))
    }

    async fn refresh_snapshot(&self) -> Option<(String, String)> {
        let state = self.0.state::<AppState>();
        let client = state.tidal_client.lock().await;
        match client.refresh_token().await {
            Ok(_) => client
                .tokens()
                .map(|t| (t.access_token, client.client_id())),
            Err(e) => {
                log::debug!("tidal-report: token refresh failed: {e}");
                None
            }
        }
    }
}

pub struct TauriIdleWindow(pub tauri::WebviewWindow);

impl IdleWindow for TauriIdleWindow {
    fn run_on_main_thread(&self, task: Box<dyn FnOnce() + Send>) -> bool {
        self.0.run_on_main_thread(task).is_ok()
    }

    fn wayland_handles(&self) -> Option<WaylandHandles> {
        let gtk_win = self.0.gtk_window().ok()?;
        let gdk_win = gtk_win.window()?;
        let gdk_display = gdk_win.display();

        let display_ptr_gdk: *mut gdk::ffi::GdkDisplay = gdk_display.to_glib_none().0;
        let window_ptr_gdk: *mut gdk::ffi::GdkWindow = gdk_win.to_glib_none().0;
        let display = unsafe {
            gdk_wayland_sys::gdk_wayland_display_get_wl_display(display_ptr_gdk as *mut _)
        };
        let surface =
            unsafe { gdk_wayland_sys::gdk_wayland_window_get_wl_surface(window_ptr_gdk as *mut _) };
        Some(WaylandHandles {
            display: display as *mut _,
            surface: surface as *mut _,
        })
    }
}

#[cfg(target_os = "linux")]
fn emit<S: serde::Serialize + Clone>(app: &AppHandle, event: &str, payload: S) {
    app.emit(event, payload).ok();
}

#[cfg(target_os = "linux")]
pub struct TauriMprisHost(pub AppHandle);

#[cfg(target_os = "linux")]
impl sone_services::mpris::MprisHost for TauriMprisHost {
    fn handle_request(&self, request: sone_services::mpris::MprisRequest) {
        use sone_services::mpris::MprisRequest;
        let app = &self.0;
        match request {
            MprisRequest::TogglePlay => emit(app, "tray:toggle-play", ()),
            MprisRequest::Play => emit(app, "mpris:play", ()),
            MprisRequest::Pause => emit(app, "mpris:pause", ()),
            MprisRequest::Stop => emit(app, "mpris:stop", ()),
            MprisRequest::Next => emit(app, "tray:next-track", ()),
            MprisRequest::Previous => emit(app, "tray:prev-track", ()),
            MprisRequest::Seek { offset_secs } => emit(app, "mpris:seek", offset_secs),
            MprisRequest::SetVolume { volume } => emit(app, "mpris:set-volume", volume),
            MprisRequest::SetShuffle { enabled } => emit(app, "mpris:set-shuffle", enabled),
            MprisRequest::SetLoopMode { mode } => emit(app, "mpris:set-loop-status", mode),
            MprisRequest::SetFullscreen { fullscreen } => {
                emit(app, "mpris:set-fullscreen", fullscreen)
            }
            MprisRequest::SetPosition { position_secs } => {
                emit(app, "mpris:set-position", position_secs)
            }
            MprisRequest::OpenUri { uri } => emit(app, "mpris:open-uri", uri),
            MprisRequest::Raise => crate::tray::restore_window(app),
            MprisRequest::Quit => app.exit(0),
        }
    }

    fn position_secs(&self) -> Option<f64> {
        let state = self.0.try_state::<AppState>()?;
        state.audio_player.get_position().ok().map(f64::from)
    }
}
