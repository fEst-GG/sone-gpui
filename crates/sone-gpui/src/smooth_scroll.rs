use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::*;

use crate::animation::{Curve, Motion, Timing};

const NOTCH_DISTANCE_PX: f32 = 186.;
const LINES_PER_NOTCH: f32 = 3.;
const SCROLL_DURATION: Duration = Duration::from_millis(250);

struct Animation {
    from: f32,
    target: f32,
    last_offset: f32,
    started_at: Instant,
    timing: Timing,
    is_running: bool,
}

#[derive(Clone)]
pub struct SmoothScroll {
    handle: ScrollHandle,
    animation: Rc<RefCell<Animation>>,
}

impl SmoothScroll {
    pub fn new(handle: &ScrollHandle) -> Self {
        Self {
            handle: handle.clone(),
            animation: Rc::new(RefCell::new(Animation {
                from: 0.,
                target: 0.,
                last_offset: 0.,
                started_at: Instant::now(),
                timing: Motion::default().timing(SCROLL_DURATION, Curve::Scroll),
                is_running: false,
            })),
        }
    }

    #[cfg(test)]
    pub fn target_offset(&self) -> f32 {
        self.animation.borrow().target
    }

    fn is_following(&self, animation: &Animation) -> bool {
        let current = f32::from(self.handle.offset().y);
        animation.is_running && (current - animation.last_offset).abs() < 1.
    }

    fn base_offset(&self, animation: &Animation) -> f32 {
        match self.is_following(animation) {
            true => animation.target,
            false => f32::from(self.handle.offset().y),
        }
    }

    fn can_scroll_by(&self, delta: f32) -> bool {
        let max = f32::from(self.handle.max_offset().y);
        let base = self.base_offset(&self.animation.borrow());
        (base + delta).clamp(-max, 0.) != base.clamp(-max, 0.)
    }

    fn scroll_by(&self, delta: f32, motion: Motion, now: Instant) {
        let max = f32::from(self.handle.max_offset().y);
        let mut animation = self.animation.borrow_mut();
        let current = f32::from(self.handle.offset().y);
        let base = self.base_offset(&animation);
        animation.from = current;
        animation.target = (base + delta).clamp(-max, 0.);
        animation.last_offset = current;
        animation.started_at = now;
        animation.timing = motion.timing(SCROLL_DURATION, Curve::Scroll);
        animation.is_running = true;
    }

    fn jump_by(&self, delta: f32) {
        let max = f32::from(self.handle.max_offset().y);
        let offset = self.handle.offset();
        let y = (f32::from(offset.y) + delta).clamp(-max, 0.);
        self.handle.set_offset(point(offset.x, px(y)));
        self.animation.borrow_mut().is_running = false;
    }

    fn clamp_offset(&self) {
        let max = f32::from(self.handle.max_offset().y);
        let offset = self.handle.offset();
        let y = f32::from(offset.y).clamp(-max, 0.);
        self.handle.set_offset(point(offset.x, px(y)));
    }

    fn defer_clamp(&self, cx: &mut App) {
        let smooth = self.clone();
        cx.defer(move |_| smooth.clamp_offset());
    }

    fn advance(&self, now: Instant) -> bool {
        let mut animation = self.animation.borrow_mut();
        if !animation.is_running {
            return false;
        }
        let current = f32::from(self.handle.offset().y);
        if (current - animation.last_offset).abs() >= 1. {
            animation.is_running = false;
            return false;
        }
        let max = f32::from(self.handle.max_offset().y);
        let target = animation.target.clamp(-max, 0.);
        let elapsed = now.saturating_duration_since(animation.started_at);
        let offset =
            animation.from + (target - animation.from) * animation.timing.progress(elapsed);
        self.handle
            .set_offset(point(self.handle.offset().x, px(offset)));
        animation.last_offset = offset;
        animation.is_running = elapsed < animation.timing.length();
        true
    }

    pub fn render_listener(&self) -> impl IntoElement {
        let smooth = self.clone();
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, cx| {
                if smooth.advance(cx.background_executor().now()) {
                    window.request_animation_frame();
                }
                let view_id = window.current_view();
                window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble
                        || event.modifiers.shift
                        || !hitbox.should_handle_scroll(window)
                    {
                        return;
                    }
                    match event.delta {
                        ScrollDelta::Lines(lines) if lines.y != 0. => {
                            let delta = lines.y / LINES_PER_NOTCH * NOTCH_DISTANCE_PX;
                            if !smooth.can_scroll_by(delta) {
                                if smooth.is_following(&smooth.animation.borrow()) {
                                    cx.stop_propagation();
                                } else {
                                    smooth.defer_clamp(cx);
                                }
                                return;
                            }
                            let now = cx.background_executor().now();
                            smooth.scroll_by(delta, Motion::read(cx), now);
                        }
                        ScrollDelta::Pixels(pixels) if pixels.y != px(0.) => {
                            if !smooth.can_scroll_by(f32::from(pixels.y)) {
                                smooth.defer_clamp(cx);
                                return;
                            }
                            smooth.jump_by(f32::from(pixels.y));
                        }
                        _ => return,
                    }
                    cx.notify(view_id);
                    cx.stop_propagation();
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui_kit::base::Root;
    use gpui_kit::{
        div, point, px, size, AppContext, Context, Entity, InteractiveElement, IntoElement,
        ParentElement, Render, ScrollDelta, ScrollEvent, ScrollHandle, StatefulInteractiveElement,
        StyleRefinement, Styled, TestAppContext, VisualTestContext, Window,
    };

    use super::{SmoothScroll, NOTCH_DISTANCE_PX, SCROLL_DURATION};
    use crate::animation::{Curve, Motion};

    struct Harness {
        handle: ScrollHandle,
        smooth: SmoothScroll,
        render_count: usize,
    }

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.render_count += 1;
            div()
                .relative()
                .size_full()
                .child(
                    div()
                        .id("scroller")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&self.handle)
                        .child(div().h(px(5000.)).w_full()),
                )
                .child(self.smooth.render_listener())
        }
    }

    struct Columns([Entity<Harness>; 2]);

    impl Render for Columns {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .flex()
                .children(self.0.clone().map(|column| {
                    let style = StyleRefinement::default().size_full();
                    div().w(px(400.)).h_full().child(column.cached(style))
                }))
        }
    }

    #[gpui_kit::test]
    fn a_wheel_notch_redraws_only_the_view_it_scrolls(cx: &mut TestAppContext) {
        let columns = [(); 2].map(|_| {
            let handle = ScrollHandle::new();
            cx.new(|_| Harness {
                smooth: SmoothScroll::new(&handle),
                handle,
                render_count: 0,
            })
        });
        let root = cx.new(|_| Columns(columns.clone()));
        let (_, cx) = cx.add_window_view(|window, cx| Root::new(root, window, cx));
        cx.simulate_resize(size(px(800.), px(600.)));
        cx.run_until_parked();
        let count_renders = |cx: &gpui_kit::VisualTestContext| {
            columns
                .clone()
                .map(|column| column.read_with(cx, |column, _| column.render_count))
        };
        let previous_counts = count_renders(cx);

        cx.simulate_event(ScrollEvent {
            position: point(px(200.), px(300.)),
            delta: ScrollDelta::Lines(point(0., -3.)),
            ..Default::default()
        });
        cx.run_until_parked();

        let counts = count_renders(cx);
        assert!(counts[0] > previous_counts[0]);
        assert_eq!(counts[1], previous_counts[1]);
    }

    fn open_scroller(
        cx: &mut TestAppContext,
    ) -> (ScrollHandle, SmoothScroll, &mut VisualTestContext) {
        let handle = ScrollHandle::new();
        let smooth = SmoothScroll::new(&handle);
        let view_smooth = smooth.clone();
        let view_handle = handle.clone();
        let (_, cx) = cx.add_window_view(|window, cx| {
            let harness = cx.new(|_| Harness {
                handle: view_handle,
                smooth: view_smooth,
                render_count: 0,
            });
            Root::new(harness, window, cx)
        });
        cx.simulate_resize(size(px(800.), px(600.)));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        (handle, smooth, cx)
    }

    fn send_wheel_notch(cx: &mut VisualTestContext) {
        cx.simulate_event(ScrollEvent {
            position: point(px(400.), px(300.)),
            delta: ScrollDelta::Lines(point(0., -3.)),
            ..Default::default()
        });
    }

    fn draw_next_frame(cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.draw(cx).clear(cx);
        });
    }

    #[gpui_kit::test]
    fn a_wheel_notch_sets_the_scaled_target(cx: &mut TestAppContext) {
        let (_, smooth, cx) = open_scroller(cx);

        send_wheel_notch(cx);

        let animation = smooth.animation.borrow();
        assert!(animation.is_running);
        assert_eq!(animation.target, -NOTCH_DISTANCE_PX);
    }

    #[gpui_kit::test]
    fn a_wheel_notch_eases_on_the_executor_clock(cx: &mut TestAppContext) {
        let (handle, _, cx) = open_scroller(cx);

        send_wheel_notch(cx);
        draw_next_frame(cx);
        assert_eq!(handle.offset().y, px(0.));

        cx.executor().advance_clock(SCROLL_DURATION);
        draw_next_frame(cx);
        assert_eq!(handle.offset().y, px(-NOTCH_DISTANCE_PX));
    }

    #[gpui_kit::test]
    fn a_notch_toward_the_edge_it_is_easing_to_keeps_the_easing(cx: &mut TestAppContext) {
        let (handle, _, cx) = open_scroller(cx);
        let max = f32::from(handle.max_offset().y);
        handle.set_offset(point(px(0.), px(100. - max)));
        draw_next_frame(cx);

        send_wheel_notch(cx);
        draw_next_frame(cx);
        send_wheel_notch(cx);
        draw_next_frame(cx);

        assert_eq!(handle.offset().y, px(100. - max));
        cx.executor().advance_clock(SCROLL_DURATION);
        draw_next_frame(cx);
        assert_eq!(handle.offset().y, px(-max));
    }

    #[test]
    fn the_offset_eases_out_from_the_start_to_the_target() {
        let timing = Motion::default().timing(SCROLL_DURATION, Curve::Scroll);
        let at = |millis| -100. * timing.progress(Duration::from_millis(millis));
        assert_eq!(at(0), 0.);
        assert!(at(60) < -50.);
        assert_eq!(at(250), -100.);
        assert_eq!(at(1000), -100.);
    }
}
