use std::time::Duration;

use gpui_kit::*;
use serde_json::{json, Value};

use super::model::{ContentPrefs, QueueSnapshot, Repeat};
use super::Player;
use crate::backend::AppState;

const QUEUE_KEY: &str = "playback_queue";
const POSITION_KEY: &str = "playback_position";
const MODES_KEY: &str = "playback_modes";
const POSITION_SAVE_TICKS: u32 = 20;
const SAVE_DELAY: Duration = Duration::from_secs(1);

impl Player {
    pub(super) fn schedule_queue_save(&mut self, cx: &mut Context<Self>) {
        if self.queue_save_task.is_some() {
            return;
        }
        self.queue_save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            this.update(cx, |this, cx| {
                this.queue_save_task = None;
                this.save_queue(cx).detach();
            })
            .ok();
        }));
    }

    pub(super) fn schedule_position_save(&mut self, cx: &mut Context<Self>) {
        if self.position_save_task.is_some() {
            return;
        }
        self.position_save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            this.update(cx, |this, cx| {
                this.position_save_task = None;
                this.save_position(cx).detach();
            })
            .ok();
        }));
    }

    pub(super) fn save_position_on_tick(&mut self, cx: &mut Context<Self>) {
        if !self.is_playing || self.is_starting {
            return;
        }
        self.save_ticks += 1;
        if self.save_ticks.is_multiple_of(POSITION_SAVE_TICKS) {
            self.schedule_position_save(cx);
        }
    }

    pub(super) fn save_on_quit(&mut self, cx: &mut Context<Self>) -> Task<()> {
        let position = self.save_position(cx);
        let queue = self.queue_save_task.take().map(|_| self.save_queue(cx));
        cx.background_executor().spawn(async move {
            position.await;
            if let Some(queue) = queue {
                queue.await;
            }
        })
    }

    pub(super) fn save_queue(&self, cx: &mut Context<Self>) -> Task<()> {
        let snapshot = self.model.snapshot(0);
        self.save_document(QUEUE_KEY, "queue", cx, move |user_id| {
            serde_json::to_value(QueueSnapshot {
                user_id,
                ..snapshot
            })
        })
    }

    pub(super) fn save_position(&self, cx: &mut Context<Self>) -> Task<()> {
        let qid = self.model.current().map(|entry| entry.qid);
        let position_secs = self.position_secs;
        self.save_document(POSITION_KEY, "position", cx, move |user_id| {
            Ok(json!({ "user_id": user_id, "qid": qid, "position_secs": position_secs }))
        })
    }

    fn save_document(
        &self,
        key: &'static str,
        name: &'static str,
        cx: &mut Context<Self>,
        build: impl FnOnce(u64) -> serde_json::Result<Value> + Send + 'static,
    ) -> Task<()> {
        let collection = AppState::global(cx).collection.clone();
        cx.background_executor().spawn(async move {
            let store = collection.store();
            let result = match store.account() {
                Ok(Some(account)) => build(account.user_id)
                    .map_err(|e| e.to_string())
                    .and_then(|value| store.set_preference(key, &value).map_err(|e| e.to_string())),
                Ok(None) => return,
                Err(e) => Err(e.to_string()),
            };
            if let Err(e) = result {
                log::warn!("[playback] the {name} was not saved: {e}");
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
        self.set_content_prefs(ContentPrefs::load(&store), cx);
        let user_id = store
            .account()
            .ok()
            .flatten()
            .map(|account| account.user_id);
        self.restore_queue(user_id, cx);
    }

    pub fn restore_queue(&mut self, user_id: Option<u64>, cx: &mut Context<Self>) {
        let store = AppState::global(cx).collection.store().clone();
        let saved = store.preference(QUEUE_KEY).ok().flatten();
        let snapshot = saved
            .filter(|value| !value.is_null())
            .and_then(|value| serde_json::from_value::<QueueSnapshot>(value).ok())
            .filter(|snapshot| user_id == Some(snapshot.user_id));
        let Some(snapshot) = snapshot else {
            return;
        };
        self.model.restore(snapshot);
        let saved_position = store.preference(POSITION_KEY).ok().flatten();
        let current_qid = self.model.current().map(|entry| entry.qid);
        let position_secs = saved_position
            .filter(|value| {
                value["user_id"].as_u64() == user_id && value["qid"].as_u64() == current_qid
            })
            .and_then(|value| value["position_secs"].as_f64())
            .unwrap_or(0.) as f32;
        self.position_secs = position_secs;
        self.restored_position_secs = (position_secs > 0.).then_some(position_secs);
        cx.notify();
    }

    pub fn end_session(&mut self, cx: &mut Context<Self>) {
        self.stop(cx);
        self.report_session_ended(cx);
        self.save_position(cx).detach();
        if self.queue_save_task.take().is_some() {
            self.save_queue(cx).detach();
        }
        self.position_save_task = None;
        self.position_secs = 0.;
        self.restored_position_secs = None;
        self.model.clear_all();
        cx.notify();
    }

    pub fn sign_out(&mut self, cx: &mut Context<Self>) {
        self.report_signed_out(cx);
        self.stop(cx);
        self.queue_save_task = None;
        self.position_save_task = None;
        self.position_secs = 0.;
        self.restored_position_secs = None;
        self.model.clear_all();
        cx.notify();
        let store = AppState::global(cx).collection.store().clone();
        for key in [QUEUE_KEY, POSITION_KEY] {
            if let Err(e) = store.set_preference(key, &Value::Null) {
                log::warn!("[playback] {key} was not removed: {e}");
            }
        }
    }
}
