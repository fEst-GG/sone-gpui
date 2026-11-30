use gpui_kit::*;

use super::view::VideoView;
use crate::animation::{Curve, Motion, Transition};
use crate::maximized_player::{hide_cursor, ControlsVisibility, FADE_DURATION, HIDE_DELAY};

impl VideoView {
    pub(super) fn reset_controls(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.controls = ControlsVisibility::new();
        self.controls_fade = Transition::new(1., FADE_DURATION, Curve::Standard);
        self.schedule_hide(window, cx);
    }

    pub(super) fn wake(
        &mut self,
        pointer: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let was_visible = self.controls.is_visible();
        if !self.controls.wake(pointer) {
            return;
        }
        if !was_visible {
            self.controls_fade
                .retarget(1., Motion::read(cx), cx.background_executor().now());
            cx.notify();
        }
        self.schedule_hide(window, cx);
    }

    fn schedule_hide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.hide_task = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(HIDE_DELAY).await;
            this.update_in(cx, |this, window, cx| this.expire_controls(window, cx))
                .ok();
        }));
    }

    fn is_dragging(&self, cx: &App) -> bool {
        self.drag_ratio.is_some() || self.volume.read(cx).is_dragging()
    }

    fn expire_controls(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.video_player.read(cx).is_maximized() {
            return;
        }
        self.controls.expire(self.is_dragging(cx));
        if !self.controls.is_visible() {
            self.controls_fade
                .retarget(0., Motion::read(cx), cx.background_executor().now());
            window.defer(cx, hide_cursor);
        }
        cx.notify();
    }

    pub(super) fn follow_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_dragging = self.is_dragging(cx);
        if is_dragging == self.was_dragging {
            return;
        }
        self.was_dragging = is_dragging;
        if !is_dragging {
            self.wake(None, window, cx);
        }
    }
}
