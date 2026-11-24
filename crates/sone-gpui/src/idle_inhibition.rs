use std::future::Future;
use std::sync::Arc;

use gpui_kit::{App, Global};
use sone_services::idle_inhibit::{IdleInhibitor, IdleWindow, WaylandHandles};
use tokio::sync::Mutex;

use crate::backend::AppState;

pub struct NullIdleWindow;

impl IdleWindow for NullIdleWindow {
    fn run_on_main_thread(&self, _task: Box<dyn FnOnce() + Send>) -> bool {
        false
    }

    fn wayland_handles(&self) -> Option<WaylandHandles> {
        None
    }
}

pub struct IdleInhibition {
    inhibitor: Arc<Mutex<IdleInhibitor>>,
    window: Arc<dyn IdleWindow>,
}

impl Global for IdleInhibition {}

impl IdleInhibition {
    pub fn init(window: Arc<dyn IdleWindow>, cx: &mut App) {
        let inhibitor = Arc::new(Mutex::new(IdleInhibitor::new()));
        cx.set_global(Self { inhibitor, window });
        cx.on_app_quit(|cx| Self::release_all(cx)).detach();
    }

    #[allow(dead_code)]
    pub fn acquire(holder: &str, cx: &App) {
        let this = cx.global::<Self>();
        let (inhibitor, window) = (Arc::clone(&this.inhibitor), Arc::clone(&this.window));
        let holder = holder.to_string();
        drop(AppState::global(cx).spawn_detached(async move {
            inhibitor.lock().await.acquire(&holder, &window).await;
        }));
    }

    #[allow(dead_code)]
    pub fn release(holder: &str, cx: &App) {
        let inhibitor = Arc::clone(&cx.global::<Self>().inhibitor);
        let holder = holder.to_string();
        drop(AppState::global(cx).spawn_detached(async move {
            inhibitor.lock().await.release(&holder).await;
        }));
    }

    pub fn release_all(cx: &App) -> impl Future<Output = ()> {
        let task = cx.try_global::<Self>().map(|this| {
            let inhibitor = Arc::clone(&this.inhibitor);
            AppState::global(cx).spawn_detached(async move {
                inhibitor.lock().await.uninhibit().await;
            })
        });
        async move {
            if let Some(task) = task {
                let _ = task.await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use sone_services::idle_inhibit::IdleWindow;

    use super::NullIdleWindow;

    #[test]
    fn a_null_window_offers_no_native_surface_and_runs_nothing() {
        let window = NullIdleWindow;
        assert!(window.wayland_handles().is_none());
        assert!(!window.run_on_main_thread(Box::new(|| panic!("must not run"))));
    }
}
