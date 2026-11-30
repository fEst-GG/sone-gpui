use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::*;

use crate::animation::{Curve, Motion};
use crate::redraw::notify_after_draw;

const EDGE_THRESHOLD: f32 = 10.;
const SCROLL_DURATION: Duration = Duration::from_millis(350);
const FRAME_INTERVAL: Duration = Duration::from_millis(8);

pub struct HorizontalScroll {
    handle: ScrollHandle,
    has_scrolled: Cell<bool>,
    max_offset: Rc<Cell<Pixels>>,
    task: Option<Task<()>>,
}

impl HorizontalScroll {
    pub fn new() -> Self {
        Self {
            handle: ScrollHandle::new(),
            has_scrolled: Cell::new(false),
            max_offset: Rc::default(),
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

    pub fn probe(&self) -> impl IntoElement {
        let (handle, max_offset) = (self.handle.clone(), self.max_offset.clone());
        canvas(
            move |_, window, cx| {
                let measured_offset = handle.max_offset().x;
                if max_offset.replace(measured_offset) != measured_offset {
                    notify_after_draw(window, cx);
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0()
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
        let started_at = cx.background_executor().now();
        let timing = Motion::read(cx).timing(SCROLL_DURATION, Curve::Scroll);
        let handle = self.handle.clone();
        self.task = Some(cx.spawn(async move |this, cx| loop {
            let elapsed = cx
                .background_executor()
                .now()
                .saturating_duration_since(started_at);
            let progress = timing.progress(elapsed);
            handle.set_offset(point(px(start + (target - start) * progress), px(0.)));
            if this.update(cx, |_, cx| cx.notify()).is_err() || elapsed >= timing.length() {
                break;
            }
            cx.background_executor().timer(FRAME_INTERVAL).await;
        }));
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::base::Root;
    use gpui_kit::{
        div, point, px, size, AppContext, Context, Entity, InteractiveElement, IntoElement,
        ParentElement, Render, StatefulInteractiveElement, StyleRefinement, Styled, TestAppContext,
        Window,
    };

    use super::{HorizontalScroll, FRAME_INTERVAL, SCROLL_DURATION};

    struct Row {
        scroll: HorizontalScroll,
        can_scroll: bool,
    }

    impl Render for Row {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.scroll.has_scrolled.set(true);
            self.can_scroll = self.scroll.can_scroll_right();
            div()
                .size_full()
                .child(
                    div()
                        .id("row")
                        .w_full()
                        .flex()
                        .overflow_x_scroll()
                        .track_scroll(self.scroll.handle())
                        .child(div().w(px(400.)).h(px(20.)).flex_shrink_0()),
                )
                .child(self.scroll.probe())
        }
    }

    struct Harness(Entity<Row>);

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let style = StyleRefinement::default().size_full();
            div().size_full().child(self.0.clone().cached(style))
        }
    }

    #[gpui_kit::test]
    fn a_reused_row_follows_the_width_of_the_window(cx: &mut TestAppContext) {
        let row = cx.new(|_| Row {
            scroll: HorizontalScroll::new(),
            can_scroll: false,
        });
        let harness = cx.new(|_| Harness(row.clone()));
        let (_, cx) = cx.add_window_view(|window, cx| Root::new(harness, window, cx));

        for (width, can_scroll) in [(200., true), (600., false), (200., true)] {
            cx.simulate_resize(size(px(width), px(100.)));
            cx.run_until_parked();
            assert_eq!(row.read_with(cx, |row, _| row.can_scroll), can_scroll);
        }
    }

    #[gpui_kit::test]
    fn a_page_scroll_eases_on_the_executor_clock(cx: &mut TestAppContext) {
        let row = cx.new(|_| Row {
            scroll: HorizontalScroll::new(),
            can_scroll: false,
        });
        let harness = cx.new(|_| Harness(row.clone()));
        let (_, cx) = cx.add_window_view(|window, cx| Root::new(harness, window, cx));
        cx.simulate_resize(size(px(200.), px(100.)));
        cx.run_until_parked();
        let offset_x = |cx: &mut gpui_kit::VisualTestContext| {
            row.read_with(cx, |row, _| f32::from(row.scroll.handle().offset().x))
        };

        row.update(cx, |row, cx| row.scroll.scroll_by(1., 0.5, 0., cx));
        cx.run_until_parked();
        assert_eq!(offset_x(cx), 0.);

        for _ in 0..(SCROLL_DURATION.as_millis() / FRAME_INTERVAL.as_millis() + 2) {
            cx.executor().advance_clock(FRAME_INTERVAL);
            cx.run_until_parked();
        }
        assert_eq!(offset_x(cx), -100.);
    }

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
