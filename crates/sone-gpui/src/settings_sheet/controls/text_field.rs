use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::DISABLED_OPACITY;
use crate::appearance::DerivedTheme;

#[derive(IntoElement)]
pub struct TextField {
    id: &'static str,
    input: Entity<InputState>,
    text_size: f32,
    is_disabled: bool,
}

impl TextField {
    pub fn new(id: &'static str, input: &Entity<InputState>) -> Self {
        Self {
            id,
            input: input.clone(),
            text_size: 12.,
            is_disabled: false,
        }
    }

    pub fn text_size(mut self, text_size: f32) -> Self {
        self.text_size = text_size;
        self
    }

    pub fn disabled(mut self, is_disabled: bool) -> Self {
        self.is_disabled = is_disabled;
        self
    }
}

impl RenderOnce for TextField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let id = self.id;
        let is_focused = self.input.read(cx).focus_handle(cx).is_focused(window);
        let border = match is_focused {
            true => theme.accent.alpha(0.5),
            false => theme.border_subtle,
        };
        div()
            .id(id)
            .debug_selector(move || id.to_string())
            .w_full()
            .px(px(10.))
            .py(px(2.))
            .rounded_md()
            .bg(theme.bg_inset)
            .border_1()
            .border_color(border)
            .text_size(px(self.text_size))
            .text_color(theme.text_primary)
            .when(self.is_disabled, |this| this.opacity(DISABLED_OPACITY))
            .child(
                Input::new(&self.input)
                    .appearance(false)
                    .bordered(false)
                    .focus_bordered(false)
                    .disabled(self.is_disabled),
            )
    }
}
