use gpui_kit::*;
use serde_json::{json, Value};
use sone_store::{LibraryStore, StoreError};

use super::model::{BlockReason, ContentPrefs};
use super::Player;
use crate::toast::{ToastKind, Toaster};

pub const BLOCKED_OPACITY: f32 = 0.5;

const CONTENT_KEY: &str = "content_prefs";

struct ActiveContentPrefs(ContentPrefs);

impl Global for ActiveContentPrefs {}

impl ContentPrefs {
    pub fn current(cx: &App) -> Self {
        cx.try_global::<ActiveContentPrefs>()
            .map_or_else(Self::default, |active| active.0)
    }

    pub fn load(store: &LibraryStore) -> Self {
        let saved = store.preference(CONTENT_KEY).unwrap_or_else(|e| {
            log::warn!("[playback] the content preferences could not be read: {e}");
            None
        });
        let allows = |key: &str| {
            saved
                .as_ref()
                .and_then(|value| value[key].as_bool())
                .unwrap_or(true)
        };
        Self {
            allow_explicit: allows("allow_explicit"),
            allow_ai: allows("allow_ai"),
        }
    }

    pub fn save(&self, store: &LibraryStore) -> Result<(), StoreError> {
        let value: Value = json!({
            "allow_explicit": self.allow_explicit,
            "allow_ai": self.allow_ai,
        });
        store.set_preference(CONTENT_KEY, &value)
    }
}

impl Player {
    pub fn content_prefs(&self) -> ContentPrefs {
        self.model.content_prefs()
    }

    pub fn set_content_prefs(&mut self, content_prefs: ContentPrefs, cx: &mut Context<Self>) {
        self.model.set_content_prefs(content_prefs);
        cx.set_global(ActiveContentPrefs(content_prefs));
        cx.refresh_windows();
        cx.notify();
    }

    pub fn has_playback(&self) -> bool {
        self.model.current_track().is_some()
            || !self.model.manual().is_empty()
            || !self.model.context().is_empty()
    }

    pub fn reset_for_content_change(&mut self, cx: &mut Context<Self>) {
        self.stop(cx);
        self.position_secs = 0.;
        self.restored_position_secs = None;
        self.model.clear_all();
        self.notify_queue_changed(cx);
    }

    pub(super) fn show_blocked(reason: BlockReason, cx: &mut Context<Self>) {
        Toaster::show(reason.message(), ToastKind::Info, cx);
    }
}
