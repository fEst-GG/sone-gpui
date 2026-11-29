use gpui_kit::*;

use super::{RootView, Screen};
use crate::menu::MenuHost;
use crate::tv::{TvMode, TvShell};

impl RootView {
    pub(super) fn sync_tv_shell(&mut self, cx: &mut Context<Self>) {
        let is_shown =
            TvMode::global(cx).read(cx).is_on() && matches!(self.screen, Screen::Library(_));
        MenuHost::global(cx).update(cx, |host, _| host.set_dialog_handed_off(is_shown));
        match (is_shown, self.tv_shell.is_some()) {
            (true, false) => {
                let player = self.player.clone();
                self.tv_shell = Some(cx.new(|cx| TvShell::new(player, cx)));
            }
            (false, true) => self.tv_shell = None,
            _ => return,
        }
        cx.notify();
    }
}
