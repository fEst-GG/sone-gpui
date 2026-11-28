mod host;
#[cfg(test)]
mod tests;

use std::sync::{Arc, OnceLock};

use gpui_kit::*;
use sone_services::tray::{TrayHandle, TrayIcon};
use tidal_client::settings::Settings;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

use crate::backend::AppState;
use crate::main_window::MainWindow;
use crate::media_session::build_metadata;
use crate::playback::Player;
use crate::video::VideoPlayer;
use host::ChannelTrayHost;

const ICON: &[u8] = include_bytes!("../../assets/icons/sone.png");
const IDLE_TOOLTIP: &str = "Sone";

pub enum TrayRequest {
    Show,
    TogglePlay,
    NextTrack,
    PreviousTrack,
    Quit,
}

pub enum TrayEvent {
    Request(TrayRequest),
    Registered,
    Failed,
}

pub trait TraySink: 'static {
    fn set_tooltip(&self, text: String);
}

pub trait AppControl: 'static {
    fn restore_window(&self, cx: &mut App);
    fn quit(&self, cx: &mut App);
}

struct RuntimeTray(UnboundedSender<String>);

impl RuntimeTray {
    fn start(handle: Arc<OnceLock<TrayHandle>>, runtime: &tokio::runtime::Handle) -> Self {
        let (tooltips, mut receiver) = unbounded_channel::<String>();
        runtime.spawn(async move {
            while let Some(text) = receiver.recv().await {
                if let Some(handle) = handle.get() {
                    handle.update_tooltip(text).await;
                }
            }
        });
        Self(tooltips)
    }
}

impl TraySink for RuntimeTray {
    fn set_tooltip(&self, text: String) {
        let _ = self.0.send(text);
    }
}

struct MainWindowControl;

impl AppControl for MainWindowControl {
    fn quit(&self, cx: &mut App) {
        cx.quit();
    }

    fn restore_window(&self, cx: &mut App) {
        MainWindow::show(cx);
    }
}

pub struct Tray {
    sink: Box<dyn TraySink>,
    app: Box<dyn AppControl>,
    player: Entity<Player>,
    is_minimize_enabled: bool,
    is_registered: bool,
    tooltip: String,
    _event_task: Task<()>,
    _subscription: Subscription,
}

struct ActiveTray {
    tray: Entity<Tray>,
}

impl Global for ActiveTray {}

impl Tray {
    pub fn init(player: Entity<Player>, settings: &Settings, cx: &mut App) {
        let (events, receiver) = unbounded_channel();
        let handle = Arc::new(OnceLock::new());
        let state = AppState::global(cx);
        let sink = RuntimeTray::start(handle.clone(), &state.runtime_handle());
        register(events, handle, state);
        let tray = Self::with_parts(
            Box::new(sink),
            Box::new(MainWindowControl),
            receiver,
            settings.minimize_to_tray,
            player,
            cx,
        );
        Self::activate(tray, cx);
    }

    pub fn set_minimize_enabled(is_enabled: bool, cx: &mut App) {
        let Some(active) = cx.try_global::<ActiveTray>() else {
            return;
        };
        active.tray.clone().update(cx, |tray, cx| {
            tray.is_minimize_enabled = is_enabled;
            tray.update_quit_mode(cx);
        });
    }

    pub(crate) fn activate(tray: Entity<Self>, cx: &mut App) {
        cx.set_global(ActiveTray { tray });
    }

    pub(crate) fn with_parts(
        sink: Box<dyn TraySink>,
        app: Box<dyn AppControl>,
        events: UnboundedReceiver<TrayEvent>,
        is_minimize_enabled: bool,
        player: Entity<Player>,
        cx: &mut App,
    ) -> Entity<Self> {
        cx.new(|cx| {
            let event_task = cx.spawn(async move |this: WeakEntity<Self>, cx| {
                let mut events = events;
                while let Some(event) = events.recv().await {
                    if this
                        .update(cx, |this, cx| this.handle_event(event, cx))
                        .is_err()
                    {
                        break;
                    }
                }
            });
            let subscription = cx.observe(&player, |this, _, cx| this.publish_tooltip(cx));
            Self {
                sink,
                app,
                player,
                is_minimize_enabled,
                is_registered: false,
                tooltip: String::new(),
                _event_task: event_task,
                _subscription: subscription,
            }
        })
    }

    pub fn keeps_app_alive(cx: &App) -> bool {
        cx.try_global::<ActiveTray>()
            .is_some_and(|active| active.tray.read(cx).keeps_app_alive_without_window())
    }

    fn keeps_app_alive_without_window(&self) -> bool {
        self.is_minimize_enabled && self.is_registered
    }

    fn update_quit_mode(&self, cx: &mut Context<Self>) {
        let mode = match self.keeps_app_alive_without_window() {
            true => QuitMode::Explicit,
            false => QuitMode::LastWindowClosed,
        };
        cx.set_quit_mode(mode);
    }

    fn handle_event(&mut self, event: TrayEvent, cx: &mut Context<Self>) {
        let player = self.player.clone();
        match event {
            TrayEvent::Registered => {
                self.is_registered = true;
                self.update_quit_mode(cx);
                self.tooltip.clear();
                self.publish_tooltip(cx);
            }
            TrayEvent::Failed => {
                self.is_registered = false;
                self.update_quit_mode(cx);
                if cx.windows().is_empty() {
                    self.app.restore_window(cx);
                }
            }
            TrayEvent::Request(TrayRequest::Show) => self.app.restore_window(cx),
            TrayEvent::Request(TrayRequest::TogglePlay) => {
                match VideoPlayer::try_global(cx).filter(|video| video.read(cx).is_open()) {
                    Some(video) => video.update(cx, |video, cx| video.toggle_play(cx)),
                    None => player.update(cx, |player, cx| player.toggle_play(cx)),
                }
            }
            TrayEvent::Request(TrayRequest::NextTrack) => {
                player.update(cx, |player, cx| player.play_next(cx))
            }
            TrayEvent::Request(TrayRequest::PreviousTrack) => {
                player.update(cx, |player, cx| player.play_previous(cx))
            }
            TrayEvent::Request(TrayRequest::Quit) => self.app.quit(cx),
        }
    }

    fn publish_tooltip(&mut self, cx: &mut Context<Self>) {
        if !self.is_registered {
            return;
        }
        let text = match self.player.read(cx).current_track() {
            Some(track) => {
                let metadata = build_metadata(track, false);
                format!("{} — {}", metadata.title, metadata.artist)
            }
            None => IDLE_TOOLTIP.to_string(),
        };
        if text != self.tooltip {
            self.sink.set_tooltip(text.clone());
            self.tooltip = text;
        }
    }
}

fn register(
    events: UnboundedSender<TrayEvent>,
    handle: Arc<OnceLock<TrayHandle>>,
    state: &AppState,
) {
    let icon = match TrayIcon::from_png(ICON) {
        Ok(icon) => icon,
        Err(e) => {
            log::warn!("[tray] the icon was not decoded: {e}");
            let _ = events.send(TrayEvent::Failed);
            return;
        }
    };
    let host = Arc::new(ChannelTrayHost(events.clone()));
    drop(state.spawn_detached(async move {
        match sone_services::tray::spawn(host, icon).await {
            Ok(registered) => {
                let _ = handle.set(registered);
                let _ = events.send(TrayEvent::Registered);
            }
            Err(e) => {
                log::warn!("[tray] the tray icon was not registered: {e}");
                let _ = events.send(TrayEvent::Failed);
            }
        }
    }));
}
