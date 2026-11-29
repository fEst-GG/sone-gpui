use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::*;

use crate::animation::{Curve, Motion, TimingExt};
use crate::appearance::DerivedTheme;

const HIGHLIGHT_DURATION: Duration = Duration::from_secs(2);
const HIGHLIGHT_HOLD_RATIO: f32 = 0.6;

#[derive(Default)]
pub struct TrackFocus {
    requested_id: Option<u64>,
    highlighted_id: Rc<Cell<Option<u64>>>,
    is_scroll_pending: Rc<Cell<bool>>,
    top_inset: Pixels,
    motion: Motion,
    _highlight_task: Option<Task<()>>,
}

impl TrackFocus {
    pub fn new(track_id: Option<u64>) -> Self {
        Self {
            requested_id: track_id,
            ..Self::default()
        }
    }

    pub fn requested_id(&self) -> Option<u64> {
        self.requested_id
    }

    #[cfg(test)]
    pub fn highlighted_id(&self) -> Option<u64> {
        self.highlighted_id.get()
    }

    pub fn start<V: 'static>(
        &mut self,
        is_present: bool,
        scroll: &ScrollHandle,
        top_inset: f32,
        cx: &mut Context<V>,
    ) -> bool {
        let track_id = self.requested_id.take();
        let is_untouched = scroll.offset().y == px(0.);
        let Some(track_id) = track_id.filter(|_| is_present && is_untouched) else {
            return false;
        };
        let highlighted_id = self.highlighted_id.clone();
        highlighted_id.set(Some(track_id));
        self.top_inset = px(top_inset);
        self.is_scroll_pending.set(true);
        self.motion = Motion::read(cx);
        let duration = self
            .motion
            .scale(HIGHLIGHT_DURATION)
            .max(HIGHLIGHT_DURATION);
        self._highlight_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(duration).await;
            highlighted_id.set(None);
            this.update(cx, |_, cx| cx.notify()).ok();
        }));
        true
    }

    pub fn render_row(
        &self,
        row: Stateful<Div>,
        track_id: u64,
        scroll: &ScrollHandle,
        theme: &DerivedTheme,
    ) -> AnyElement {
        if self.highlighted_id.get() != Some(track_id) {
            return row.into_any_element();
        }
        let centering = center_in_viewport(
            scroll.clone(),
            self.is_scroll_pending.clone(),
            self.top_inset,
        );
        let color = theme.hl_med;
        row.child(centering)
            .with_timing(
                "track-highlight",
                self.motion.timing(HIGHLIGHT_DURATION, Curve::Linear),
                move |row, progress| row.bg(fade_highlight(color, progress)),
            )
            .into_any_element()
    }
}

pub(crate) fn fade_highlight(base: Rgba, progress: f32) -> Rgba {
    let fade = (progress - HIGHLIGHT_HOLD_RATIO) / (1. - HIGHLIGHT_HOLD_RATIO);
    Rgba {
        a: base.a * (1. - fade.clamp(0., 1.)),
        ..base
    }
}

fn center_in_viewport(
    handle: ScrollHandle,
    is_pending: Rc<Cell<bool>>,
    top_inset: Pixels,
) -> impl IntoElement {
    canvas(
        move |bounds, window, _| {
            if !is_pending.get() {
                return;
            }
            let viewport = handle.bounds();
            if viewport.size.height == px(0.) {
                window.request_animation_frame();
                return;
            }
            is_pending.set(false);
            let offset = handle.offset();
            let visible_center =
                viewport.top() + top_inset + (viewport.size.height - top_inset) / 2.;
            let shift = bounds.center().y - visible_center;
            let y = (offset.y - shift).max(-handle.max_offset().y).min(px(0.));
            handle.set_offset(point(offset.x, y));
            window.refresh();
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}
