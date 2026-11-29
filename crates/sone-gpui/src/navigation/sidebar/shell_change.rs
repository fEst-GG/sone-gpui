use std::time::Instant;

use gpui_kit::*;

use super::class_change::{HeldMode, WIDTH_SEGMENT};
use super::Sidebar;
use crate::animation::{Curve, Motion};

impl Sidebar {
    pub(super) fn hide(
        &mut self,
        previous_mode: HeldMode,
        motion: Motion,
        now: Instant,
        cx: &mut Context<Self>,
    ) {
        self.settle(now);
        self.is_slot_clipped = true;
        self.held_mode = Some(previous_mode);
        let timing = motion.scene_timing(WIDTH_SEGMENT, Curve::Standard);
        self.width.retarget_with(self.target_width(), timing, now);
        self._switch_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(motion.duration()).await;
            this.update(cx, |this, cx| {
                this.held_mode = None;
                this._switch_task = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }
}
