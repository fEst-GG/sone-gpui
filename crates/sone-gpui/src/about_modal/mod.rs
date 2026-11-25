mod sections;
#[cfg(test)]
mod tests;

use std::time::Duration;

use gpui_kit::*;

use crate::appearance::{ease_out, DerivedTheme};

const CARD_WIDTH: f32 = 420.;
const CARD_DURATION: Duration = Duration::from_millis(200);
const CARD_OFFSET: f32 = 24.;
pub struct AboutModal {
    is_open: bool,
    opened_count: usize,
    needs_focus: bool,
    focus_handle: FocusHandle,
}

impl AboutModal {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            is_open: false,
            opened_count: 0,
            needs_focus: false,
            focus_handle: cx.focus_handle(),
        }
    }

    pub fn open(&mut self, cx: &mut Context<Self>) {
        if self.is_open {
            return;
        }
        self.is_open = true;
        self.opened_count += 1;
        self.needs_focus = true;
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.is_open = false;
        cx.notify();
    }

    #[cfg(test)]
    pub fn is_open(&self) -> bool {
        self.is_open
    }
}

impl Render for AboutModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.is_open {
            return div().into_any_element();
        }
        if self.needs_focus {
            self.needs_focus = false;
            window.focus(&self.focus_handle, cx);
        }
        let theme = *DerivedTheme::global(cx);
        let card = div()
            .id("about-card")
            .debug_selector(|| "about-card".into())
            .track_focus(&self.focus_handle)
            .w(px(CARD_WIDTH))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded_xl()
            .bg(theme.bg_elevated)
            .shadow_2xl()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.close(cx);
                }
            }))
            .child(self.render_close(&theme, cx))
            .child(self.render_identity(&theme))
            .child(self.render_support(&theme))
            .child(self.render_disclaimer(&theme))
            .with_animation(
                ("about-card-in", self.opened_count),
                Animation::new(CARD_DURATION).with_easing(ease_out),
                |this, progress| {
                    this.opacity(progress)
                        .relative()
                        .top(px(CARD_OFFSET * (1. - progress)))
                },
            );
        div()
            .id("about-modal")
            .debug_selector(|| "about-modal".into())
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(black().opacity(0.6))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.close(cx)),
            )
            .child(card)
            .into_any_element()
    }
}
