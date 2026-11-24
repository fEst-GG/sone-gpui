use std::time::{Duration, Instant};

use gpui_kit::*;

const EDGE_THRESHOLD: f32 = 10.;
const DURATION: Duration = Duration::from_millis(350);
const FRAME: Duration = Duration::from_millis(8);

pub struct HorizontalScroll {
    handle: ScrollHandle,
    task: Option<Task<()>>,
}

impl HorizontalScroll {
    pub fn new() -> Self {
        Self {
            handle: ScrollHandle::new(),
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
        offset < f32::from(self.handle.max_offset().x) - EDGE_THRESHOLD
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
            let progress = (started_at.elapsed().as_secs_f32() / DURATION.as_secs_f32()).min(1.);
            let eased = 1. - (1. - progress).powi(3);
            handle.set_offset(point(px(start + (target - start) * eased), px(0.)));
            if this.update(cx, |_, cx| cx.notify()).is_err() || progress >= 1. {
                break;
            }
            cx.background_executor().timer(FRAME).await;
        }));
    }
}
