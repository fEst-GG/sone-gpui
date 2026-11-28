use gpui_kit::*;

use crate::appearance::{DerivedTheme, TypeRole};

pub struct DragPill {
    title: SharedString,
    theme: DerivedTheme,
}

impl DragPill {
    pub fn new(title: SharedString, theme: DerivedTheme) -> Self {
        Self { title, theme }
    }
}

impl Render for DragPill {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_3()
            .py_1()
            .rounded_md()
            .bg(self.theme.bg_surface)
            .border_1()
            .border_color(self.theme.border_popover)
            .text_size(px(13.))
            .font_weight(TypeRole::TitleSmall.weight())
            .text_color(self.theme.text_primary)
            .child(self.title.clone())
    }
}
