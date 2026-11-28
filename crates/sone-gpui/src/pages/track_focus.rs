use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::*;

use crate::appearance::DerivedTheme;

const HIGHLIGHT_DURATION: Duration = Duration::from_secs(2);
const HIGHLIGHT_HOLD_RATIO: f32 = 0.6;

#[derive(Default)]
pub struct TrackFocus {
    requested_id: Option<u64>,
    highlighted_id: Rc<Cell<Option<u64>>>,
    is_scroll_pending: Rc<Cell<bool>>,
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
        cx: &mut Context<V>,
    ) -> bool {
        let track_id = self.requested_id.take();
        let is_untouched = scroll.offset().y == px(0.);
        let Some(track_id) = track_id.filter(|_| is_present && is_untouched) else {
            return false;
        };
        let highlighted_id = self.highlighted_id.clone();
        highlighted_id.set(Some(track_id));
        self.is_scroll_pending.set(true);
        self._highlight_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HIGHLIGHT_DURATION).await;
            highlighted_id.set(None);
            this.update(cx, |_, cx| cx.notify()).ok();
        }));
        true
    }

    pub fn render_row(
        &self,
        row: Stateful<Div>,
        track_id: u64,
        theme: &DerivedTheme,
    ) -> AnyElement {
        if self.highlighted_id.get() != Some(track_id) {
            return row.into_any_element();
        }
        let color = theme.hl_med;
        row.with_animation(
            "track-highlight",
            Animation::new(HIGHLIGHT_DURATION),
            move |row, progress| row.bg(fade_highlight(color, progress)),
        )
        .into_any_element()
    }

    pub fn render_centered_row(
        &self,
        row: Stateful<Div>,
        track_id: u64,
        scroll: &ScrollHandle,
        theme: &DerivedTheme,
    ) -> AnyElement {
        if self.highlighted_id.get() != Some(track_id) {
            return row.into_any_element();
        }
        let centering = center_in_viewport(scroll.clone(), self.is_scroll_pending.clone());
        self.render_row(row.child(centering), track_id, theme)
    }
}

pub(crate) fn fade_highlight(base: Rgba, progress: f32) -> Rgba {
    let fade = (progress - HIGHLIGHT_HOLD_RATIO) / (1. - HIGHLIGHT_HOLD_RATIO);
    Rgba {
        a: base.a * (1. - fade.clamp(0., 1.)),
        ..base
    }
}

fn center_in_viewport(handle: ScrollHandle, is_pending: Rc<Cell<bool>>) -> impl IntoElement {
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
            let shift = bounds.center().y - viewport.center().y;
            let y = (offset.y - shift).max(-handle.max_offset().y).min(px(0.));
            handle.set_offset(point(offset.x, y));
            window.refresh();
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}
