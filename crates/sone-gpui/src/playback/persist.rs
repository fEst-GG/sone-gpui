use std::time::Duration;

use gpui_kit::*;
use serde_json::{json, Value};

use super::model::{QueueSnapshot, Repeat};
use super::Player;
use crate::backend::AppState;

const QUEUE_KEY: &str = "playback_queue";
const MODES_KEY: &str = "playback_modes";
const POSITION_SAVE_TICKS: u32 = 20;
const SAVE_DELAY: Duration = Duration::from_secs(1);

impl Player {
    pub(super) fn schedule_save(&mut self, cx: &mut Context<Self>) {
        if self.save_task.is_some() {
            return;
        }
        self.save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            this.update(cx, |this, cx| {
                this.save_task = None;
                this.save_now(cx).detach();
            })
            .ok();
        }));
    }

    pub(super) fn schedule_position_save(&mut self, cx: &mut Context<Self>) {
        if !self.is_playing || self.is_starting {
            return;
        }
        self.save_ticks += 1;
        if self.save_ticks.is_multiple_of(POSITION_SAVE_TICKS) {
            self.schedule_save(cx);
        }
    }

    pub(super) fn save_now(&self, cx: &mut Context<Self>) -> Task<()> {
        let snapshot = self.model.snapshot(0, self.position_secs);
        let collection = AppState::global(cx).collection.clone();
        cx.background_executor().spawn(async move {
            let store = collection.store();
            let result = match store.account() {
                Ok(Some(account)) => {
                    let snapshot = QueueSnapshot {
                        user_id: account.user_id,
                        ..snapshot
                    };
                    serde_json::to_value(&snapshot)
                        .map_err(|e| e.to_string())
                        .and_then(|value| {
                            store
                                .set_preference(QUEUE_KEY, &value)
                                .map_err(|e| e.to_string())
                        })
                }
                Ok(None) => return,
                Err(e) => Err(e.to_string()),
            };
            if let Err(e) = result {
                log::warn!("[playback] the queue was not saved: {e}");
            }
        })
    }

    pub(super) fn save_modes(&self, cx: &mut Context<Self>) {
        let modes = json!({
            "shuffle": self.model.is_shuffled(),
            "repeat": self.model.repeat().to_index(),
            "autoplay": self.model.is_autoplay_enabled(),
        });
        let store = AppState::global(cx).collection.store();
        if let Err(e) = store.set_preference(MODES_KEY, &modes) {
            log::warn!("[playback] the playback modes were not saved: {e}");
        }
    }

    pub fn restore(&mut self, cx: &mut Context<Self>) {
        let store = AppState::global(cx).collection.store().clone();
        if let Ok(Some(modes)) = store.preference(MODES_KEY) {
            self.model
                .set_repeat(Repeat::from_index(modes["repeat"].as_u64().unwrap_or(0)));
            self.model
                .set_autoplay(modes["autoplay"].as_bool().unwrap_or(false));
            self.model
                .set_shuffled(modes["shuffle"].as_bool().unwrap_or(false));
        }
        let account = store.account().ok().flatten();
        let saved = store.preference(QUEUE_KEY).ok().flatten();
        let snapshot = saved
            .filter(|value| !value.is_null())
            .and_then(|value| serde_json::from_value::<QueueSnapshot>(value).ok())
            .filter(|snapshot| account.is_some_and(|account| account.user_id == snapshot.user_id));
        if let Some(snapshot) = snapshot {
            self.position_secs = snapshot.position_secs;
            self.restored_position_secs =
                (snapshot.position_secs > 0.).then_some(snapshot.position_secs);
            self.model.restore(snapshot);
        }
        cx.notify();
    }

    pub fn sign_out(&mut self, cx: &mut Context<Self>) {
        self.stop(cx);
        self.save_task = None;
        self.position_secs = 0.;
        self.restored_position_secs = None;
        self.model.clear_all();
        cx.notify();
        let store = AppState::global(cx).collection.store().clone();
        if let Err(e) = store.set_preference(QUEUE_KEY, &Value::Null) {
            log::warn!("[playback] the saved queue was not removed: {e}");
        }
    }
}
