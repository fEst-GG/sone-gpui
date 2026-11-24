use gpui_kit::Context;

use super::Player;

#[allow(dead_code)]
impl Player {
    pub fn play_queue_entry(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(pending) = self.model.play_at(index) {
            self.begin_pending(pending, false, cx);
        }
    }

    pub fn remove_from_queue(&mut self, index: usize, cx: &mut Context<Self>) {
        self.model.remove_at(index);
        self.notify_queue_changed(cx);
    }

    pub fn reorder_queue(&mut self, order: &[u64], manual_count: usize, cx: &mut Context<Self>) {
        self.model.reorder(order, manual_count);
        self.notify_queue_changed(cx);
    }

    pub fn clear_queue(&mut self, cx: &mut Context<Self>) {
        self.resume_task = None;
        self.model.clear_queue();
        self.notify_queue_changed(cx);
    }
}
