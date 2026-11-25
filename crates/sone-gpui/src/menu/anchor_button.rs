use gpui_kit::base::ElementExt;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::AnchorBounds;
use crate::appearance::DerivedTheme;

pub struct AnchorButton {
    pub id: ElementId,
    pub icon: &'static str,
    pub icon_size: f32,
    pub padding: f32,
    pub tooltip: Option<&'static str>,
    pub color: Rgba,
}

impl AnchorButton {
    pub fn render(
        self,
        theme: &DerivedTheme,
        on_open: impl Fn(Bounds<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Stateful<Div> {
        let anchor = AnchorBounds::default();
        let hover_text = theme.text_primary;
        let group = SharedString::from(format!("anchor-{}", self.id));
        let selector = group.to_string();
        let tooltip = self.tooltip;
        div()
            .id(self.id)
            .debug_selector(|| selector)
            .group(group.clone())
            .p(px(self.padding))
            .rounded_full()
            .cursor_pointer()
            .when_some(tooltip, |this, tooltip| {
                this.tooltip(move |window, cx| Tooltip::new(tooltip).build(window, cx))
            })
            .child(
                svg()
                    .path(self.icon)
                    .size(px(self.icon_size))
                    .text_color(self.color)
                    .group_hover(group, move |style| style.text_color(hover_text)),
            )
            .on_prepaint({
                let anchor = anchor.clone();
                move |bounds, _, _| anchor.set(bounds)
            })
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                on_open(anchor.get(), window, cx);
            })
    }
}
