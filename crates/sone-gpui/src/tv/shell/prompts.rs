use gpui_kit::*;

use super::{StackEntry, TvShell};
use crate::menu::DialogRequest;
use crate::navigation::AppView;
use crate::tv::prompt::{PromptClosed, TvPrompt};

pub(super) struct OpenPrompt {
    pub(super) prompt: Entity<TvPrompt>,
    saved_focus: Option<SharedString>,
    _subscription: Subscription,
}

impl TvShell {
    pub(super) fn open_prompt(&mut self, request: &DialogRequest, cx: &mut Context<Self>) {
        if self.prompt.is_some() {
            return;
        }
        let prompt = cx.new(|_| TvPrompt::new(request, self.ring.clone()));
        let subscription = cx.subscribe(&prompt, |this, _, closed: &PromptClosed, cx| {
            this.close_prompt(cx);
            if let Some(uuid) = &closed.deleted_playlist {
                this.leave_deleted_playlist(uuid, cx);
            }
        });
        self.prompt = Some(OpenPrompt {
            prompt,
            saved_focus: self.ring.current(),
            _subscription: subscription,
        });
        self.ring.focus(None);
        cx.notify();
    }

    pub(super) fn close_prompt(&mut self, cx: &mut Context<Self>) {
        let is_busy = self
            .prompt
            .as_ref()
            .is_some_and(|open| open.prompt.read(cx).is_busy());
        if is_busy {
            return;
        }
        if let Some(open) = self.prompt.take() {
            self.ring.focus(open.saved_focus);
            cx.notify();
        }
    }

    fn leave_deleted_playlist(&mut self, uuid: &str, cx: &mut Context<Self>) {
        let is_deleted = |entry: &StackEntry| matches!(&entry.view, AppView::Playlist { playlist, .. } if playlist.uuid == uuid);
        let Some(index) = self.stack.iter().position(is_deleted) else {
            return;
        };
        let saved_focus = self.stack[index].saved_focus.clone();
        self.stack.truncate(index);
        if !self.is_now_playing_open {
            self.ring.focus(saved_focus);
        }
        cx.notify();
    }
}
