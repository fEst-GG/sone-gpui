use std::cell::Cell;
use std::time::{Duration, Instant};

use gpui_kit::*;

const EDGE_THRESHOLD: f32 = 10.;
const SCROLL_DURATION: Duration = Duration::from_millis(350);
const FRAME_INTERVAL: Duration = Duration::from_millis(8);

pub struct HorizontalScroll {
    handle: ScrollHandle,
    has_scrolled: Cell<bool>,
    task: Option<Task<()>>,
}

impl HorizontalScroll {
    pub fn new() -> Self {
        Self {
            handle: ScrollHandle::new(),
            has_scrolled: Cell::new(false),
            task: None,
        }
    }

    pub fn handle(&self) -> &ScrollHandle {
        &self.handle
    }

    pub fn can_scroll_left(&self) -> bool {
        -f32::from(self.handle.offset().x) > EDGE_THRESHOLD
    }

    pub fn can_scroll_right(&self) -> bool {
        let offset = -f32::from(self.handle.offset().x);
        if offset != 0. {
            self.has_scrolled.set(true);
        }
        !self.has_scrolled.get() || offset < f32::from(self.handle.max_offset().x) - EDGE_THRESHOLD
    }

    pub fn scroll_by<V: 'static>(
        &mut self,
        direction: f32,
        page_fraction: f32,
        gap: f32,
        cx: &mut Context<V>,
    ) {
        let page = f32::from(self.handle.bounds().size.width) * page_fraction + gap;
        let start = f32::from(self.handle.offset().x);
        let max = f32::from(self.handle.max_offset().x);
        let target = (start - direction * page).clamp(-max, 0.);
        let started_at = Instant::now();
        let handle = self.handle.clone();
        self.task = Some(cx.spawn(async move |this, cx| loop {
            let progress =
                (started_at.elapsed().as_secs_f32() / SCROLL_DURATION.as_secs_f32()).min(1.);
            let eased_progress = 1. - (1. - progress).powi(3);
            handle.set_offset(point(px(start + (target - start) * eased_progress), px(0.)));
            if this.update(cx, |_, cx| cx.notify()).is_err() || progress >= 1. {
                break;
            }
            cx.background_executor().timer(FRAME_INTERVAL).await;
        }));
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{point, px};

    use super::HorizontalScroll;

    #[test]
    fn the_right_arrow_stays_enabled_until_the_row_has_been_scrolled() {
        let scroll = HorizontalScroll::new();
        assert!(scroll.can_scroll_right());
        scroll.handle().set_offset(point(px(-40.), px(0.)));
        scroll.can_scroll_right();
        scroll.handle().set_offset(point(px(0.), px(0.)));
        assert!(!scroll.can_scroll_right());
    }
}
