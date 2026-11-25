mod section;

use std::rc::Rc;

use gpui_kit::*;

use crate::appearance::DerivedTheme;

pub use section::render_section_header;

pub type Handler = Rc<dyn Fn(&mut Window, &mut App)>;

pub fn is_ring_visible(handle: &FocusHandle, window: &Window) -> bool {
    handle.is_focused(window) && window.last_input_was_keyboard()
}

pub fn render_focus_ring(inset: f32, radius: f32, theme: &DerivedTheme) -> Div {
    div()
        .absolute()
        .inset(px(inset))
        .rounded(px(radius))
        .border_2()
        .border_color(theme.text_primary.alpha(0.85))
}

pub fn use_focus_handle(id: &str, suffix: &str, window: &mut Window, cx: &mut App) -> FocusHandle {
    let key = SharedString::from(format!("{id}-{suffix}"));
    window
        .use_keyed_state(key, cx, |_, cx| cx.focus_handle().tab_stop(true))
        .read(cx)
        .clone()
}
