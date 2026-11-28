//! Cross-display-server idle/screen-blanking inhibition.
//!
//! Sleep lock and screen lock, each held separately. Screen: Wayland native
//! (zwp_idle_inhibit) with D-Bus (ScreenSaver/GNOME) only as its fallback, X11 native
//! (screensaver+DPMS) alongside D-Bus, and the XDG portal as a last-resort fallback.

mod dbus;
mod surface_lifetime;
mod wayland;
mod x11;

use std::ffi::c_void;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

pub use surface_lifetime::SurfaceLifetime;

pub struct WaylandHandles {
    pub display: *mut c_void,
    pub surface: *mut c_void,
    pub lifetime: SurfaceLifetime,
}

// The pointers are only used for libwayland proxy calls, which are thread-safe, and the
// surface is only dereferenced while its lifetime is live.
unsafe impl Send for WaylandHandles {}

pub trait IdleWindow: Send + Sync {
    fn wayland_handles(&self) -> Pin<Box<dyn Future<Output = Option<WaylandHandles>> + Send + '_>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayServer {
    Wayland,
    X11,
    Unknown,
}

impl DisplayServer {
    /// Detect from the environment. Wayland wins if WAYLAND_DISPLAY is set
    /// (apps can have both set under Xwayland).
    pub fn detect() -> Self {
        Self::detect_from(
            std::env::var_os("WAYLAND_DISPLAY").is_some(),
            std::env::var_os("DISPLAY").is_some(),
        )
    }

    fn detect_from(wayland: bool, x11: bool) -> Self {
        if wayland {
            DisplayServer::Wayland
        } else if x11 {
            DisplayServer::X11
        } else {
            DisplayServer::Unknown
        }
    }
}

fn wants_dbus_screen(server: DisplayServer, is_wayland_held: bool) -> bool {
    !(server == DisplayServer::Wayland && is_wayland_held)
}

fn wants_wayland_reattach(
    server: DisplayServer,
    is_screen_held: bool,
    is_wayland_held: bool,
) -> bool {
    server == DisplayServer::Wayland && is_screen_held && !is_wayland_held
}

/// Two independent locks: `sleep` keeps the computer from suspending, `screen`
/// keeps the display from blanking or locking.
pub struct IdleInhibitor {
    sleep: bool,
    screen: bool,
    dbus: dbus::DbusInhibitor,
    x11: Option<x11::X11Inhibitor>,
    wayland: Option<wayland::WaylandInhibitor>,
}

impl Default for IdleInhibitor {
    fn default() -> Self {
        Self::new()
    }
}

impl IdleInhibitor {
    pub fn new() -> Self {
        Self {
            sleep: false,
            screen: false,
            dbus: dbus::DbusInhibitor::new(),
            x11: None,
            wayland: None,
        }
    }

    pub async fn set(&mut self, sleep: bool, screen: bool, window: &Arc<dyn IdleWindow>) {
        self.set_sleep(sleep).await;
        if screen {
            self.hold_screen(window).await;
        } else {
            self.release_screen().await;
        }
    }

    async fn set_sleep(&mut self, on: bool) {
        if on == self.sleep {
            return;
        }
        self.sleep = on;
        if on {
            self.dbus.hold_sleep().await;
        } else {
            self.dbus.release_sleep().await;
        }
    }

    /// Runs every applicable layer for the detected display server — no
    /// short-circuit.
    async fn hold_screen(&mut self, window: &Arc<dyn IdleWindow>) {
        if self.screen {
            return;
        }
        self.screen = true;

        let server = DisplayServer::detect();
        log::info!("screen inhibit requested (display server: {server:?})");

        match server {
            DisplayServer::Wayland => {
                self.wayland = wayland::WaylandInhibitor::start(window).await;
            }
            DisplayServer::X11 => {
                self.x11 = x11::X11Inhibitor::start();
            }
            DisplayServer::Unknown => {}
        }

        let native_screen = self.wayland.is_some() || self.x11.is_some();
        let dbus_screen =
            wants_dbus_screen(server, self.wayland.is_some()) && self.dbus.hold_screen().await;

        if !native_screen && !dbus_screen {
            log::warn!("no native/D-Bus screen inhibition succeeded; trying portal");
            self.dbus.hold_screen_portal().await;
        }
    }

    async fn release_screen(&mut self) {
        if !self.screen {
            return;
        }
        self.screen = false;
        if let Some(mut x) = self.x11.take() {
            x.stop();
        }
        if let Some(w) = self.wayland.take() {
            w.stop();
        }
        self.dbus.release_screen().await;
        log::info!("screen inhibit released");
    }

    pub fn release_surface(&mut self) {
        if let Some(w) = self.wayland.take() {
            w.stop();
        }
    }

    pub async fn attach_surface(&mut self, window: &Arc<dyn IdleWindow>) {
        if wants_wayland_reattach(DisplayServer::detect(), self.screen, self.wayland.is_some()) {
            self.wayland = wayland::WaylandInhibitor::start(window).await;
        }
    }

    /// Releases both locks (logout, exit).
    pub async fn uninhibit(&mut self) {
        self.set_sleep(false).await;
        self.release_screen().await;
    }
}

#[cfg(test)]
mod tests {
    use super::{wants_dbus_screen, wants_wayland_reattach, DisplayServer};

    #[test]
    fn a_new_surface_is_inhibited_only_while_the_screen_is_held_without_one() {
        assert!(wants_wayland_reattach(DisplayServer::Wayland, true, false));
        assert!(!wants_wayland_reattach(DisplayServer::Wayland, true, true));
        assert!(!wants_wayland_reattach(
            DisplayServer::Wayland,
            false,
            false
        ));
        assert!(!wants_wayland_reattach(DisplayServer::X11, true, false));
    }

    #[test]
    fn dbus_is_skipped_only_when_the_wayland_inhibitor_is_held() {
        assert!(!wants_dbus_screen(DisplayServer::Wayland, true));
        assert!(wants_dbus_screen(DisplayServer::Wayland, false));
        assert!(wants_dbus_screen(DisplayServer::X11, false));
        assert!(wants_dbus_screen(DisplayServer::Unknown, false));
    }

    #[test]
    fn wayland_wins_when_both_set() {
        assert_eq!(
            DisplayServer::detect_from(true, true),
            DisplayServer::Wayland
        );
    }

    #[test]
    fn x11_when_only_display_set() {
        assert_eq!(DisplayServer::detect_from(false, true), DisplayServer::X11);
    }

    #[test]
    fn wayland_when_only_wayland_set() {
        assert_eq!(
            DisplayServer::detect_from(true, false),
            DisplayServer::Wayland
        );
    }

    #[test]
    fn unknown_when_neither_set() {
        assert_eq!(
            DisplayServer::detect_from(false, false),
            DisplayServer::Unknown
        );
    }
}
