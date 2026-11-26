use std::future::Future;
use std::sync::Arc;

use gpui_kit::{App, Global};
use sone_services::idle_inhibit::{IdleInhibitor, IdleWindow, WaylandHandles};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::sync::oneshot;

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

enum Command {
    Set { sleep: bool, screen: bool },
    ReleaseAll(oneshot::Sender<()>),
}

pub struct IdleInhibition {
    commands: Option<UnboundedSender<Command>>,
    sleep: bool,
    screen: bool,
}

impl Global for IdleInhibition {}

impl IdleInhibition {
    pub fn init(window: Arc<dyn IdleWindow>, cx: &mut App) {
        let (sender, receiver) = unbounded_channel();
        drop(AppState::global(cx).spawn_detached(run_commands(receiver, window)));
        cx.set_global(Self {
            commands: Some(sender),
            sleep: false,
            screen: false,
        });
        cx.on_app_quit(Self::release_all).detach();
    }

    #[cfg(test)]
    pub fn init_without_backend(cx: &mut App) {
        cx.set_global(Self {
            commands: None,
            sleep: false,
            screen: false,
        });
    }

    #[cfg(test)]
    pub fn is_sleep_held(cx: &App) -> bool {
        cx.global::<Self>().sleep
    }

    #[cfg(test)]
    pub fn is_screen_held(cx: &App) -> bool {
        cx.global::<Self>().screen
    }

    pub fn set(sleep: bool, screen: bool, cx: &mut App) {
        let this = cx.global_mut::<Self>();
        if (this.sleep, this.screen) == (sleep, screen) {
            return;
        }
        this.sleep = sleep;
        this.screen = screen;
        if let Some(commands) = &this.commands {
            let _ = commands.send(Command::Set { sleep, screen });
        }
    }

    pub fn release_all(cx: &mut App) -> impl Future<Output = ()> {
        let done = if cx.has_global::<Self>() {
            let this = cx.global_mut::<Self>();
            this.sleep = false;
            this.screen = false;
            let (sender, receiver) = oneshot::channel();
            this.commands
                .as_ref()
                .and_then(|commands| commands.send(Command::ReleaseAll(sender)).ok())
                .map(|()| receiver)
        } else {
            None
        };
        async move {
            if let Some(done) = done {
                let _ = done.await;
            }
        }
    }
}

async fn run_commands(mut commands: UnboundedReceiver<Command>, window: Arc<dyn IdleWindow>) {
    let mut inhibitor = IdleInhibitor::new();
    while let Some(command) = commands.recv().await {
        match command {
            Command::Set { sleep, screen } => inhibitor.set(sleep, screen, &window).await,
            Command::ReleaseAll(done) => {
                inhibitor.uninhibit().await;
                let _ = done.send(());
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
