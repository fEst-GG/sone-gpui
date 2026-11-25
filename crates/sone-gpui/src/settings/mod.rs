mod file;
#[cfg(test)]
mod setter_tests;
mod setters;
#[cfg(test)]
mod tests;

use std::future::Future;

use gpui_kit::*;
use tidal_client::settings::Settings;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::sync::oneshot;

pub use file::{SettingsChange, SettingsFile};

use crate::backend::AppState;
use crate::playback::Player;
use crate::toast::{ToastKind, Toaster};

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct SettingsChanged {
    pub keys: Vec<String>,
}

type Edit = Box<dyn FnOnce(&mut Settings) + Send>;

struct SaveJob {
    edit: Edit,
    completion: oneshot::Sender<Result<(), String>>,
}

#[allow(dead_code)]
pub struct AppSettings {
    saves: UnboundedSender<SaveJob>,
    current: Settings,
    player: Entity<Player>,
    _change_task: Task<()>,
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
        Self {
            saves,
            current,
            player,
            _change_task: change_task,
        }
    }

    #[allow(dead_code)]
    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<ActiveSettings>().0.clone()
    }

    #[allow(dead_code)]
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
        let save_result = self.save(edit);
        cx.spawn(async move |this, cx| match save_result.await {
            Ok(()) => {
                this.update(cx, |this, cx| effect(this, cx)).ok();
            }
            Err(message) => {
                log::error!("[settings] {message}");
                cx.update(|cx| Toaster::show("Settings were not saved", ToastKind::Error, cx));
            }
        })
        .detach();
    }

    fn apply(&mut self, change: SettingsChange, cx: &mut Context<Self>) {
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
