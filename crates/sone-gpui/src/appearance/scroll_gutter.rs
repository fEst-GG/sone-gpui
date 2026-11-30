use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::*;

use super::{has_overflow, SCROLLBAR_WIDTH};
use crate::redraw::notify_after_draw;

// Content that fits beside the gutter can overflow without it, so hiding the gutter would bring
// it back a few frames later, forever. One that keeps coming back this fast is pinned instead.
const OSCILLATION_WINDOW: Duration = Duration::from_millis(500);
const MAX_OSCILLATIONS: u32 = 2;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct GutterState {
    is_shown: bool,
    hidden_at: Option<Instant>,
    oscillation_count: u32,
    pinned_size: Option<Size<Pixels>>,
}

impl GutterState {
    fn follow_layout(self, has_overflow: bool, viewport: Size<Pixels>, now: Instant) -> Self {
        match (self.is_shown, has_overflow) {
            (false, true) => {
                let is_oscillating = self
                    .hidden_at
                    .is_some_and(|hidden_at| now - hidden_at < OSCILLATION_WINDOW);
                let oscillation_count = match is_oscillating {
                    true => self.oscillation_count + 1,
                    false => 0,
                };
                Self {
                    is_shown: true,
                    hidden_at: None,
                    oscillation_count,
                    pinned_size: (oscillation_count >= MAX_OSCILLATIONS).then_some(viewport),
                }
            }
            (true, false) if self.pinned_size != Some(viewport) => Self {
                is_shown: false,
                hidden_at: Some(now),
                ..self
            },
            _ => self,
        }
    }
}

#[derive(Clone, Default)]
pub struct ScrollGutter(Rc<Cell<GutterState>>);

impl ScrollGutter {
    pub fn width(&self) -> f32 {
        match self.0.get().is_shown {
            true => SCROLLBAR_WIDTH,
            false => 0.,
        }
    }

    pub fn unpin(&self) {
        let is_shown = self.0.get().is_shown;
        self.0.set(GutterState {
            is_shown,
            ..GutterState::default()
        });
    }

    pub fn probe(&self, handle: &ScrollHandle) -> impl IntoElement {
        let (gutter, handle) = (self.clone(), handle.clone());
        canvas(
            move |_, window, cx| {
                let state = gutter.0.get();
                let next_state = state.follow_layout(
                    has_overflow(&handle),
                    handle.bounds().size,
                    cx.background_executor().now(),
                );
                gutter.0.set(next_state);
                if next_state.is_shown != state.is_shown {
                    notify_after_draw(window, cx);
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0()
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use gpui_kit::base::Root;
    use gpui_kit::{
        div, px, size, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement,
        Render, ScrollHandle, StatefulInteractiveElement, StyleRefinement, Styled, TestAppContext,
        VisualTestContext, Window,
    };

    use super::{GutterState, ScrollGutter, OSCILLATION_WINDOW};

    const HEIGHT: f32 = 600.;

    struct Column {
        handle: ScrollHandle,
        gutter: ScrollGutter,
        shown_width: f32,
        content_heights: [f32; 2],
    }

    impl Render for Column {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.shown_width = self.gutter.width();
            let content_height = self.content_heights[usize::from(self.shown_width > 0.)];
            div()
                .size_full()
                .child(
                    div()
                        .id("column")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&self.handle)
                        .child(div().h(px(content_height)).w_full()),
                )
                .child(self.gutter.probe(&self.handle))
        }
    }

    struct Harness(Entity<Column>);

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let style = StyleRefinement::default().size_full();
            div().size_full().child(self.0.clone().cached(style))
        }
    }

    fn open_column(cx: &mut TestAppContext) -> (Entity<Column>, &mut VisualTestContext) {
        let column = cx.new(|_| Column {
            handle: ScrollHandle::new(),
            gutter: ScrollGutter::default(),
            shown_width: 0.,
            content_heights: [100.; 2],
        });
        let harness = cx.new(|_| Harness(column.clone()));
        let (_, cx) = cx.add_window_view(|window, cx| Root::new(harness, window, cx));
        cx.simulate_resize(size(px(400.), px(HEIGHT)));
        cx.run_until_parked();
        (column, cx)
    }

    fn show(column: &Entity<Column>, content_heights: [f32; 2], cx: &mut VisualTestContext) -> f32 {
        column.update(cx, |column, cx| {
            column.content_heights = content_heights;
            cx.notify();
        });
        cx.run_until_parked();
        column.read_with(cx, |column, _| column.shown_width)
    }

    #[gpui_kit::test]
    fn the_gutter_follows_the_content_without_another_redraw(cx: &mut TestAppContext) {
        let (column, cx) = open_column(cx);
        for (content_height, expected_width) in [(5000., 10.), (100., 0.)] {
            assert_eq!(show(&column, [content_height; 2], cx), expected_width);
        }
    }

    #[gpui_kit::test]
    fn content_that_fits_only_beside_the_gutter_keeps_it(cx: &mut TestAppContext) {
        let (column, cx) = open_column(cx);

        for _ in 0..2 {
            assert_eq!(show(&column, [HEIGHT + 2., HEIGHT - 2.], cx), 10.);
        }
    }

    #[test]
    fn a_gutter_back_at_once_is_pinned_until_the_viewport_changes() {
        let (small, large) = (size(px(1.), px(1.)), size(px(2.), px(2.)));
        let start = Instant::now();
        let lagging_layouts = [true, true, false, false].repeat(3);
        let state = (0..).zip(lagging_layouts).fold(
            GutterState::default(),
            |state, (frame, has_overflow)| {
                let now = start + Duration::from_millis(6) * frame;
                state.follow_layout(has_overflow, small, now)
            },
        );

        assert_eq!(state.pinned_size, Some(small));
        assert!(state.follow_layout(false, small, start).is_shown);
        assert!(!state.follow_layout(false, large, start).is_shown);
    }

    #[test]
    fn a_loading_state_between_two_pages_does_not_pin_the_gutter() {
        let viewport = size(px(1.), px(1.));
        let start = Instant::now();
        let state = [true, false, true]
            .into_iter()
            .fold(GutterState::default(), |state, has_overflow| {
                state.follow_layout(has_overflow, viewport, start)
            });

        assert!(state.is_shown);
        assert_eq!(state.pinned_size, None);
    }

    #[test]
    fn a_gutter_back_after_a_while_follows_the_content_again() {
        let viewport = size(px(1.), px(1.));
        let start = Instant::now();
        let state = GutterState::default()
            .follow_layout(true, viewport, start)
            .follow_layout(false, viewport, start)
            .follow_layout(true, viewport, start + OSCILLATION_WINDOW);

        assert!(!state.follow_layout(false, viewport, start).is_shown);
    }

    #[test]
    fn an_unpinned_gutter_follows_the_content_again() {
        let viewport = size(px(1.), px(1.));
        let gutter = ScrollGutter::default();
        gutter.0.set(GutterState {
            is_shown: true,
            pinned_size: Some(viewport),
            ..GutterState::default()
        });

        gutter.unpin();

        let state = gutter.0.get();
        assert!(state.is_shown);
        assert!(
            !state
                .follow_layout(false, viewport, Instant::now())
                .is_shown
        );
    }
}
