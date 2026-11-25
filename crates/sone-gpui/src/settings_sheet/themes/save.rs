use std::time::Duration;

use gpui_kit::*;

use super::ThemesTab;
use crate::appearance::{save_colors, ThemeStore};

impl ThemesTab {
    pub(super) fn schedule_save(&mut self, delay: Duration, cx: &mut Context<Self>) {
        let Some(path) = ThemeStore::path(cx) else {
            return;
        };
        let (accent, background) = (self.accent.clone(), self.background.clone());
        self.save_task = Some(cx.spawn(async move |this, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            let saved = cx
                .background_executor()
                .spawn(async move { save_colors(&path, &accent, &background) })
                .await;
            if let Err(message) = saved {
                log::warn!("[theme] {message}");
            }
            this.update(cx, |this, _| this.save_task = None).ok();
        }));
    }

    pub(super) fn flush_pending_save(&mut self, cx: &mut App) {
        let Some(path) = ThemeStore::path(cx) else {
            return;
        };
        if self.save_task.take().is_none() {
            return;
        }
        if let Err(message) = save_colors(&path, &self.accent, &self.background) {
            log::warn!("[theme] {message}");
        }
    }
}
