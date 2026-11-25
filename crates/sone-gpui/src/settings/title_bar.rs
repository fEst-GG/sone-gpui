use gpui_kit::Context;

use super::AppSettings;
use crate::backend::AppState;
use crate::main_window::MainWindow;
use crate::toast::{ToastKind, Toaster};
use crate::window_chrome::{set_title_bar_hidden, TitleBarMode};

impl AppSettings {
    pub fn set_title_bar_mode(&mut self, mode: TitleBarMode, cx: &mut Context<Self>) {
        let has_native_decorations = mode == TitleBarMode::Native;
        let was_hidden = MainWindow::title_bar_mode(cx) == TitleBarMode::Hidden;
        let store = AppState::global(cx).collection.store().clone();
        if let Err(e) = set_title_bar_hidden(&store, mode == TitleBarMode::Hidden) {
            log::error!("[settings] the title bar preference was not saved: {e}");
            Toaster::show("Failed to update window decorations", ToastKind::Error, cx);
            return;
        }
        self.persist_or_else(
            move |settings| {
                settings.decorations = has_native_decorations;
                settings.titlebar_migration_v1 = true;
            },
            move |_, cx| {
                MainWindow::apply_title_bar_mode(mode, cx);
                cx.notify();
            },
            move |_, _| {
                if let Err(e) = set_title_bar_hidden(&store, was_hidden) {
                    log::error!("[settings] the title bar preference was not restored: {e}");
                }
            },
            cx,
        );
    }
}
