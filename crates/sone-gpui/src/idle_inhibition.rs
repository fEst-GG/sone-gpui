use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use gpui_kit::{App, Global, Window};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use sone_services::idle_inhibit::{IdleInhibitor, IdleWindow, SurfaceLifetime, WaylandHandles};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::sync::oneshot;

use crate::backend::AppState;
use crate::main_window::MainWindow;

type HandlesRequest = oneshot::Sender<Option<WaylandHandles>>;

struct MainIdleWindow {
    requests: UnboundedSender<HandlesRequest>,
}

impl IdleWindow for MainIdleWindow {
    fn wayland_handles(&self) -> Pin<Box<dyn Future<Output = Option<WaylandHandles>> + Send + '_>> {
        Box::pin(async move {
            let (sender, receiver) = oneshot::channel();
            self.requests.send(sender).ok()?;
            receiver.await.ok().flatten()
        })
    }
}

fn read_wayland_handles(window: &Window, lifetime: SurfaceLifetime) -> Option<WaylandHandles> {
    let RawWindowHandle::Wayland(surface) = HasWindowHandle::window_handle(window).ok()?.as_raw()
    else {
        return None;
    };
    let RawDisplayHandle::Wayland(display) =
        HasDisplayHandle::display_handle(window).ok()?.as_raw()
    else {
        return None;
    };
    Some(WaylandHandles {
        display: display.display.as_ptr(),
        surface: surface.surface.as_ptr(),
        lifetime,
    })
}

fn serve_handles(mut requests: UnboundedReceiver<HandlesRequest>, cx: &mut App) {
    cx.spawn(async move |cx| {
        while let Some(reply) = requests.recv().await {
            let handles = cx.update(|cx| {
                let handle = MainWindow::handle(cx)?;
                let lifetime = cx
                    .global_mut::<IdleInhibition>()
                    .surface_lifetime
                    .get_or_insert_with(SurfaceLifetime::default)
                    .clone();
                handle
                    .update(cx, |_, window, _| read_wayland_handles(window, lifetime))
                    .ok()
                    .flatten()
            });
            let _ = reply.send(handles);
        }
    })
    .detach();
}

pub(crate) enum Command {
    Set { sleep: bool, screen: bool },
    ReleaseSurface,
    AttachSurface,
    ReleaseAll(oneshot::Sender<()>),
}

pub struct IdleInhibition {
    commands: Option<UnboundedSender<Command>>,
    surface_lifetime: Option<SurfaceLifetime>,
    sleep: bool,
    screen: bool,
}

impl Global for IdleInhibition {}

impl IdleInhibition {
    pub fn init(cx: &mut App) {
        let (requests, request_receiver) = unbounded_channel();
        serve_handles(request_receiver, cx);
        let window: Arc<dyn IdleWindow> = Arc::new(MainIdleWindow { requests });
        let (sender, receiver) = unbounded_channel();
        drop(AppState::global(cx).spawn_detached(run_commands(receiver, window)));
        cx.set_global(Self {
            commands: Some(sender),
            surface_lifetime: None,
            sleep: false,
            screen: false,
        });
        cx.on_app_quit(Self::release_all).detach();
    }

    #[cfg(test)]
    pub fn init_without_backend(cx: &mut App) {
        cx.set_global(Self {
            commands: None,
            surface_lifetime: None,
            sleep: false,
            screen: false,
        });
    }

    #[cfg(test)]
    pub(crate) fn init_with_commands(cx: &mut App) -> UnboundedReceiver<Command> {
        let (sender, receiver) = unbounded_channel();
        cx.set_global(Self {
            commands: Some(sender),
            surface_lifetime: None,
            sleep: false,
            screen: false,
        });
        receiver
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

    pub fn release_surface(cx: &mut App) {
        if !cx.has_global::<Self>() {
            return;
        }
        let this = cx.global_mut::<Self>();
        if let Some(lifetime) = this.surface_lifetime.take() {
            lifetime.end();
        }
        if let Some(commands) = &this.commands {
            let _ = commands.send(Command::ReleaseSurface);
        }
    }

    pub fn attach_surface(cx: &mut App) {
        let commands = cx
            .try_global::<Self>()
            .and_then(|this| this.commands.as_ref());
        if let Some(commands) = commands {
            let _ = commands.send(Command::AttachSurface);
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
            Command::ReleaseSurface => inhibitor.release_surface(),
            Command::AttachSurface => inhibitor.attach_surface(&window).await,
            Command::ReleaseAll(done) => {
                inhibitor.uninhibit().await;
                let _ = done.send(());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;
    use sone_services::idle_inhibit::IdleWindow;

    use super::*;

    #[gpui_kit::test]
    async fn a_window_without_a_native_surface_offers_no_handles(cx: &mut TestAppContext) {
        let window = cx.update(|cx| {
            let (requests, request_receiver) = unbounded_channel();
            serve_handles(request_receiver, cx);
            MainIdleWindow { requests }
        });
        assert!(window.wayland_handles().await.is_none());
    }

    #[gpui_kit::test]
    fn a_closed_surface_is_forgotten(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let _commands = IdleInhibition::init_with_commands(cx);
            cx.global_mut::<IdleInhibition>().surface_lifetime = Some(SurfaceLifetime::default());
            IdleInhibition::release_surface(cx);
            assert!(cx.global::<IdleInhibition>().surface_lifetime.is_none());
        });
    }
}
