use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::*;

use super::AlbumView;
use crate::appearance::DerivedTheme;
use crate::pages::loading::LoadState;

const HIGHLIGHT_DURATION: Duration = Duration::from_secs(2);
const HIGHLIGHT_HOLD_RATIO: f32 = 0.6;

impl AlbumView {
    pub(super) fn start_track_focus(&mut self, cx: &mut Context<Self>) {
        let (Some(track_id), LoadState::Ready(data)) = (self.focus_track_id, &self.state) else {
            return;
        };
        self.focus_track_id = None;
        if !data.tracks.iter().any(|track| track.id == track_id) {
            return;
        }
        self.highlighted_track_id = Some(track_id);
        self.is_scroll_pending.set(true);
        self._highlight_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HIGHLIGHT_DURATION).await;
            this.update(cx, |this, cx| {
                this.highlighted_track_id = None;
                cx.notify();
            })
            .ok();
        }));
    }

    pub(super) fn render_highlighted_row(
        &self,
        row: Stateful<Div>,
        track_id: u64,
        theme: &DerivedTheme,
    ) -> AnyElement {
        if self.highlighted_track_id != Some(track_id) {
            return row.into_any_element();
        }
        let color = theme.hl_med;
        row.child(center_in_viewport(
            self.scroll.0.clone(),
            self.is_scroll_pending.clone(),
        ))
        .with_animation(
            "track-highlight",
            Animation::new(HIGHLIGHT_DURATION),
            move |row, progress| row.bg(fade_highlight(color, progress)),
        )
        .into_any_element()
    }
}

pub(super) fn fade_highlight(base: Rgba, progress: f32) -> Rgba {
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
