use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::*;

const NOTCH_DISTANCE_PX: f32 = 186.;
const LINES_PER_NOTCH: f32 = 3.;
const SCROLL_DURATION: Duration = Duration::from_millis(250);

struct Animation {
    from: f32,
    target: f32,
    last_offset: f32,
    started_at: Instant,
    is_running: bool,
}

#[derive(Clone)]
pub struct SmoothScroll {
    handle: ScrollHandle,
    animation: Rc<RefCell<Animation>>,
}

fn ease_out(progress: f32) -> f32 {
    1. - (1. - progress).powi(3)
}

fn compute_offset(from: f32, target: f32, elapsed: Duration) -> f32 {
    let progress = (elapsed.as_secs_f32() / SCROLL_DURATION.as_secs_f32()).min(1.);
    from + (target - from) * ease_out(progress)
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
                is_running: false,
            })),
        }
    }

    #[cfg(test)]
    pub fn target_offset(&self) -> f32 {
        self.animation.borrow().target
    }

    fn scroll_by(&self, delta: f32) {
        let max = f32::from(self.handle.max_offset().y);
        let mut animation = self.animation.borrow_mut();
        let current = f32::from(self.handle.offset().y);
        let is_following = animation.is_running && (current - animation.last_offset).abs() < 1.;
        let base = if is_following {
            animation.target
        } else {
            current
        };
        animation.from = current;
        animation.target = (base + delta).clamp(-max, 0.);
        animation.last_offset = current;
        animation.started_at = Instant::now();
        animation.is_running = true;
    }

    fn advance(&self) -> bool {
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
        let elapsed = animation.started_at.elapsed();
        let offset = compute_offset(animation.from, target, elapsed);
        self.handle
            .set_offset(point(self.handle.offset().x, px(offset)));
        animation.last_offset = offset;
        animation.is_running = elapsed < SCROLL_DURATION;
        true
    }

    pub fn render_listener(&self) -> impl IntoElement {
        let smooth = self.clone();
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                if smooth.advance() {
                    window.request_animation_frame();
                }
                let smooth = smooth.clone();
                window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                    let ScrollDelta::Lines(lines) = event.delta else {
                        return;
                    };
                    if phase != DispatchPhase::Bubble
                        || lines.y == 0.
                        || event.modifiers.shift
                        || !hitbox.should_handle_scroll(window)
                    {
                        return;
                    }
                    smooth.scroll_by(lines.y / LINES_PER_NOTCH * NOTCH_DISTANCE_PX);
                    window.refresh();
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
        div, point, px, size, AppContext, Context, InteractiveElement, IntoElement, ParentElement,
        Render, ScrollDelta, ScrollEvent, ScrollHandle, StatefulInteractiveElement, Styled,
        TestAppContext, Window,
    };

    use super::{compute_offset, SmoothScroll, NOTCH_DISTANCE_PX};

    struct Harness {
        handle: ScrollHandle,
        smooth: SmoothScroll,
    }

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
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

    #[gpui_kit::test]
    fn a_wheel_notch_sets_the_scaled_target(cx: &mut TestAppContext) {
        let handle = ScrollHandle::new();
        let smooth = SmoothScroll::new(&handle);
        let view_smooth = smooth.clone();
        let view_handle = handle.clone();
        let (_, cx) = cx.add_window_view(|window, cx| {
            let harness = cx.new(|_| Harness {
                handle: view_handle,
                smooth: view_smooth,
            });
            Root::new(harness, window, cx)
        });
        cx.simulate_resize(size(px(800.), px(600.)));
        cx.update(|window, cx| window.draw(cx).clear(cx));

        cx.simulate_event(ScrollEvent {
            position: point(px(400.), px(300.)),
            delta: ScrollDelta::Lines(point(0., -3.)),
            ..Default::default()
        });

        let animation = smooth.animation.borrow();
        assert!(animation.is_running);
        assert_eq!(animation.target, -NOTCH_DISTANCE_PX);
    }

    #[test]
    fn the_offset_eases_out_from_the_start_to_the_target() {
        let at = |millis| compute_offset(0., -100., Duration::from_millis(millis));
        assert_eq!(at(0), 0.);
        assert!(at(60) < -50.);
        assert_eq!(at(250), -100.);
        assert_eq!(at(1000), -100.);
    }
}
