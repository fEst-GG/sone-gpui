mod sections;
#[cfg(test)]
mod tests;

use gpui_kit::*;

use crate::appearance::DerivedTheme;
use crate::modal::Modal;
use sections::render_close;

const CARD_WIDTH: f32 = 420.;
pub struct AboutModal {
    is_open: bool,
    needs_focus: bool,
    focus_handle: FocusHandle,
}

impl AboutModal {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            is_open: false,
            needs_focus: false,
            focus_handle: cx.focus_handle(),
        }
    }

    pub fn open(&mut self, cx: &mut Context<Self>) {
        if self.is_open {
            return;
        }
        self.is_open = true;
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
        let modal = cx.entity();
        let focus_handle = self.focus_handle.clone();
        let close = move |_: &mut Window, cx: &mut App| modal.update(cx, |this, cx| this.close(cx));
        Modal::new("about-modal", close.clone())
            .panel(move |panel| {
                panel
                    .debug_selector(|| "about-card".into())
                    .track_focus(&focus_handle)
                    .w(px(CARD_WIDTH))
            })
            .child(render_close(close))
            .child(self.render_identity(&theme))
            .child(self.render_support(&theme))
            .child(self.render_disclaimer(&theme))
            .into_any_element()
    }
}
