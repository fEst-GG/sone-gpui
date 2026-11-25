use gpui_kit::*;

use super::PlaybackTab;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentKind {
    Explicit,
    Ai,
}

impl ContentKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Explicit => "explicit",
            Self::Ai => "AI",
        }
    }
}

impl PlaybackTab {
    pub(super) fn toggle_content(&mut self, kind: ContentKind, cx: &mut Context<Self>) {
        let prefs = crate::playback::ContentPrefs::current(cx);
        let is_allowed = match kind {
            ContentKind::Explicit => prefs.allow_explicit,
            ContentKind::Ai => prefs.allow_ai,
        };
        match (is_allowed, self.player.read(cx).has_playback()) {
            (false, _) => self.set_content(kind, true, cx),
            (true, true) => {
                self.pending_off = Some(kind);
                cx.notify();
            }
            (true, false) => self.set_content(kind, false, cx),
        }
    }

    pub(super) fn apply_off(&mut self, kind: ContentKind, cx: &mut Context<Self>) {
        self.set_content(kind, false, cx);
        self.pending_off = None;
        cx.notify();
    }

    fn set_content(&mut self, kind: ContentKind, is_allowed: bool, cx: &mut Context<Self>) {
        self.settings.update(cx, |settings, cx| match kind {
            ContentKind::Explicit => settings.set_allow_explicit(is_allowed, cx),
            ContentKind::Ai => settings.set_allow_ai(is_allowed, cx),
        });
    }
}
