mod content;
#[cfg(test)]
mod content_tests;
mod devices;
#[cfg(test)]
mod devices_tests;
mod file;
#[cfg(test)]
mod listenbrainz_tests;
#[cfg(test)]
mod lyrics_wake_tests;
mod output;
#[cfg(test)]
mod output_tests;
mod previous_output;
mod proxy;
#[cfg(test)]
mod proxy_tests;
#[cfg(test)]
mod report_tests;
#[cfg(test)]
mod restart_tests;
mod scrobble;
mod scrobble_flow;
#[cfg(test)]
pub(crate) mod scrobble_tests;
#[cfg(test)]
mod setter_tests;
mod setters;
mod support;
#[cfg(test)]
mod tests;
mod title_bar;
#[cfg(test)]
mod tray_tests;
mod volume;
#[cfg(test)]
mod volume_tests;

use std::future::Future;

use gpui_kit::*;
use tidal_client::settings::Settings;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::sync::oneshot;

pub use file::{SettingsChange, SettingsFile};
pub use proxy::{can_route_dash_audio, is_proxy_submittable};
pub use scrobble::{ConnectionStep, Scrobbler};
pub use support::GaplessSupport;

use crate::animation::Motion;
use crate::backend::AppState;
use crate::playback::Player;
use crate::toast::{ToastKind, Toaster};
use previous_output::PreviousOutput;

#[derive(Debug, Clone)]
pub struct SettingsChanged {
    pub keys: Vec<String>,
}

type Edit = Box<dyn FnOnce(&mut Settings) + Send>;

struct SaveJob {
    edit: Edit,
    completion: oneshot::Sender<Result<(), String>>,
}

pub struct AppSettings {
    saves: UnboundedSender<SaveJob>,
    current: Settings,
    player: Entity<Player>,
    mode: output::AudioMode,
    device: Option<String>,
    previous_output: Option<PreviousOutput>,
    scrobbler_state: scrobble::ScrobblerState,
    proxy_state: proxy::ProxyState,
    devices: devices::DeviceList,
    is_output_switching: bool,
    stored_volume: f32,
    volume_task: Option<(f32, Task<()>)>,
    _change_task: Task<()>,
    _volume_subscription: Subscription,
    _quit_subscription: Subscription,
}

struct ActiveSettings(#[allow(dead_code)] Entity<AppSettings>);

impl Global for ActiveSettings {}

impl EventEmitter<SettingsChanged> for AppSettings {}

impl AppSettings {
    pub fn init(player: Entity<Player>, cx: &mut App) {
        let state = AppState::global(cx);
        let Some(changes) = state.take_settings_changes() else {
            return;
        };
        let file = state.settings_file.clone();
        let current = file.load().unwrap_or_else(|message| {
            log::warn!("[settings] {message}");
            Settings::default()
        });
        Motion::apply(current.motion, cx);
        let settings = cx.new(|cx| Self::new(file, current, player, changes, cx));
        cx.set_global(ActiveSettings(settings));
    }

    fn new(
        file: SettingsFile,
        current: Settings,
        player: Entity<Player>,
        changes: UnboundedReceiver<SettingsChange>,
        cx: &mut Context<Self>,
    ) -> Self {
        let (saves, jobs) = unbounded_channel();
        drop(AppState::global(cx).spawn_detached(write_in_order(file, jobs)));
        let change_task = cx.spawn(async move |this, cx| {
            let mut changes = changes;
            while let Some(change) = changes.recv().await {
                if this.update(cx, |this, cx| this.apply(change, cx)).is_err() {
                    break;
                }
            }
        });
        let volume_subscription = cx.observe(&player, |this, _, cx| this.schedule_volume_save(cx));
        let quit_subscription = cx.on_app_quit(|this, cx| this.flush_volume(cx));
        Self {
            saves,
            mode: output::AudioMode::from_settings(&current),
            device: current.exclusive_device.clone(),
            previous_output: current
                .bit_perfect
                .then(|| PreviousOutput::load(AppState::global(cx).collection.store()))
                .flatten(),
            scrobbler_state: scrobble::ScrobblerState::default(),
            proxy_state: proxy::ProxyState::default(),
            devices: devices::DeviceList::default(),
            is_output_switching: false,
            stored_volume: current.volume,
            volume_task: None,
            current,
            player,
            _change_task: change_task,
            _volume_subscription: volume_subscription,
            _quit_subscription: quit_subscription,
        }
    }

    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<ActiveSettings>().0.clone()
    }

    pub fn try_global(cx: &App) -> Option<Entity<Self>> {
        cx.try_global::<ActiveSettings>()
            .map(|active| active.0.clone())
    }

    pub fn get(&self) -> &Settings {
        &self.current
    }

    pub fn save(
        &self,
        edit: impl FnOnce(&mut Settings) + Send + 'static,
    ) -> impl Future<Output = Result<(), String>> {
        let (completion, result) = oneshot::channel();
        let job = SaveJob {
            edit: Box::new(edit),
            completion,
        };
        let sent = self
            .saves
            .send(job)
            .map_err(|_| "the settings writer stopped".to_string());
        async move {
            sent?;
            result
                .await
                .map_err(|_| "the settings writer stopped".to_string())?
        }
    }

    fn persist_then(
        &self,
        edit: impl FnOnce(&mut Settings) + Send + 'static,
        effect: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.persist_or_else(edit, effect, |_, _| {}, cx);
    }

    fn persist_or_else(
        &self,
        edit: impl FnOnce(&mut Settings) + Send + 'static,
        effect: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        failure: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let save_result = self.save(edit);
        cx.spawn(async move |this, cx| match save_result.await {
            Ok(()) => {
                this.update(cx, |this, cx| effect(this, cx)).ok();
            }
            Err(message) => {
                log::error!("[settings] {message}");
                cx.update(|cx| Toaster::show("Settings were not saved", ToastKind::Error, cx));
                this.update(cx, |this, cx| failure(this, cx)).ok();
            }
        })
        .detach();
    }

    fn apply(&mut self, change: SettingsChange, cx: &mut Context<Self>) {
        Motion::apply(change.settings.motion, cx);
        self.current = change.settings;
        cx.emit(SettingsChanged { keys: change.keys });
        cx.notify();
    }
}

async fn write_in_order(file: SettingsFile, mut jobs: UnboundedReceiver<SaveJob>) {
    while let Some(job) = jobs.recv().await {
        let file = file.clone();
        let result = tokio::task::spawn_blocking(move || file.update(job.edit))
            .await
            .map_err(|e| e.to_string())
            .and_then(|result| result.map(|_| ()));
        let _ = job.completion.send(result);
    }
}
