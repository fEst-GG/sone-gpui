use gpui_kit::Context;

use super::{AppSettings, SettingsChanged};
use crate::backend::AppState;
use crate::playback::ContentPrefs;
use crate::toast::{ToastKind, Toaster};

#[allow(dead_code)]
impl AppSettings {
    pub fn set_allow_explicit(&mut self, is_allowed: bool, cx: &mut Context<Self>) {
        let prefs = ContentPrefs {
            allow_explicit: is_allowed,
            ..ContentPrefs::current(cx)
        };
        self.apply_content_prefs(prefs, "allow_explicit", cx);
    }

    pub fn set_allow_ai(&mut self, is_allowed: bool, cx: &mut Context<Self>) {
        let prefs = ContentPrefs {
            allow_ai: is_allowed,
            ..ContentPrefs::current(cx)
        };
        self.apply_content_prefs(prefs, "allow_ai", cx);
    }

    fn apply_content_prefs(&mut self, prefs: ContentPrefs, key: &str, cx: &mut Context<Self>) {
        let current = ContentPrefs::current(cx);
        if prefs == current {
            return;
        }
        let store = AppState::global(cx).collection.store().clone();
        if let Err(e) = prefs.save(&store) {
            log::error!("[settings] the content preferences were not saved: {e}");
            Toaster::show("Settings were not saved", ToastKind::Error, cx);
            return;
        }
        let is_narrowed = (current.allow_explicit && !prefs.allow_explicit)
            || (current.allow_ai && !prefs.allow_ai);
        self.player.update(cx, |player, cx| {
            player.set_content_prefs(prefs, cx);
            if is_narrowed {
                player.reset_for_content_change(cx);
            }
        });
        cx.emit(SettingsChanged {
            keys: vec![key.to_string()],
        });
    }
}
