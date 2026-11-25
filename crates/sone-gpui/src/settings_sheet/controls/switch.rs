use std::rc::Rc;
use std::time::Duration;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{is_ring_visible, render_focus_ring, use_focus_handle, Handler};
use crate::appearance::{ease_standard, DerivedTheme};

const TRACK_WIDTH: f32 = 32.;
const TRACK_HEIGHT: f32 = 18.;
const KNOB_SIZE: f32 = 14.;
const KNOB_OFF_LEFT: f32 = 2.;
const KNOB_ON_LEFT: f32 = 16.;
const KNOB_TOP: f32 = 2.;
const TRANSITION: Duration = Duration::from_millis(150);

struct Motion {
    last_is_on: bool,
    generation: usize,
}

#[derive(IntoElement)]
pub struct Switch {
    id: &'static str,
    is_on: bool,
    is_disabled: bool,
    on_toggle: Option<Handler>,
}

impl Switch {
    pub fn new(id: &'static str, is_on: bool) -> Self {
        Self {
            id,
            is_on,
            is_disabled: false,
            on_toggle: None,
        }
    }

    pub fn disabled(mut self, is_disabled: bool) -> Self {
        self.is_disabled = is_disabled;
        self
    }

    pub fn on_toggle(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(handler));
        self
    }
}

fn blend_colors(from: Rgba, to: Rgba, progress: f32) -> Rgba {
    let mix = |from: f32, to: f32| from + (to - from) * progress;
    Rgba {
        r: mix(from.r, to.r),
        g: mix(from.g, to.g),
        b: mix(from.b, to.b),
        a: mix(from.a, to.a),
    }
}

impl RenderOnce for Switch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let id = self.id;
        let focus_handle = use_focus_handle(id, "focus", window, cx);
        let motion =
            window.use_keyed_state(SharedString::from(format!("{id}-motion")), cx, |_, _| {
                Motion {
                    last_is_on: self.is_on,
                    generation: 0,
                }
            });
        motion.update(cx, |motion, _| {
            if motion.last_is_on != self.is_on {
                motion.last_is_on = self.is_on;
                motion.generation += 1;
            }
        });
        let generation = motion.read(cx).generation;
        let is_on = self.is_on;
        let (off_color, on_color) = (theme.border_subtle, theme.accent);
        let place = move |track: Div, color: Rgba, left: f32| {
            track.bg(color).child(
                div()
                    .debug_selector(move || format!("{id}-knob"))
                    .absolute()
                    .top(px(KNOB_TOP))
                    .left(px(left))
                    .size(px(KNOB_SIZE))
                    .rounded_full()
                    .bg(theme.text_primary),
            )
        };
        let is_ringed = is_ring_visible(&focus_handle, window);
        let track = div()
            .relative()
            .w(px(TRACK_WIDTH))
            .h(px(TRACK_HEIGHT))
            .flex_shrink_0()
            .rounded_full();
        let track = match generation {
            0 => match is_on {
                true => place(track, on_color, KNOB_ON_LEFT),
                false => place(track, off_color, KNOB_OFF_LEFT),
            }
            .into_any_element(),
            _ => {
                let (from, to) = match is_on {
                    true => ((off_color, KNOB_OFF_LEFT), (on_color, KNOB_ON_LEFT)),
                    false => ((on_color, KNOB_ON_LEFT), (off_color, KNOB_OFF_LEFT)),
                };
                track
                    .with_animation(
                        SharedString::from(format!("{id}-transition-{generation}")),
                        Animation::new(TRANSITION).with_easing(ease_standard),
                        move |track, progress| {
                            let color = blend_colors(from.0, to.0, progress);
                            place(track, color, from.1 + (to.1 - from.1) * progress)
                        },
                    )
                    .into_any_element()
            }
        };
        div()
            .id(id)
            .debug_selector(move || id.to_string())
            .relative()
            .flex_shrink_0()
            .when(!self.is_disabled, |this| this.track_focus(&focus_handle))
            .when(self.is_disabled, |this| this.cursor_not_allowed())
            .when_some(
                self.on_toggle.filter(|_| !self.is_disabled),
                |this, toggle| this.on_click(move |_, window, cx| toggle(window, cx)),
            )
            .child(track)
            .when(is_ringed, |this| {
                this.child(render_focus_ring(-3., 4., &theme))
            })
    }
}
