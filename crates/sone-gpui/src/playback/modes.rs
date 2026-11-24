use gpui_kit::Context;

use super::model::Repeat;
use super::Player;

impl Player {
    pub fn is_shuffled(&self) -> bool {
        self.model.is_shuffled()
    }

    pub fn repeat(&self) -> Repeat {
        self.model.repeat()
    }

    #[allow(dead_code)]
    pub fn is_autoplay_enabled(&self) -> bool {
        self.model.is_autoplay_enabled()
    }

    pub fn toggle_shuffle(&mut self, cx: &mut Context<Self>) {
        self.model.toggle_shuffle(&mut self.random);
        self.save_modes(cx);
        self.notify_queue_changed(cx);
    }

    pub fn cycle_repeat(&mut self, cx: &mut Context<Self>) {
        self.set_repeat(self.model.repeat().cycle(), cx);
    }

    pub fn set_repeat(&mut self, repeat: Repeat, cx: &mut Context<Self>) {
        self.model.set_repeat(repeat);
        self.save_modes(cx);
        self.notify_queue_changed(cx);
    }

    #[allow(dead_code)]
    pub fn set_autoplay(&mut self, is_enabled: bool, cx: &mut Context<Self>) {
        self.model.set_autoplay(is_enabled);
        self.save_modes(cx);
        cx.notify();
    }
}
