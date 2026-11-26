use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::{new_tooltip, DerivedTheme, TypeRole};
use crate::settings_sheet::controls::{is_ring_visible, render_focus_ring, use_focus_handle};

type Handler = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct CloseButton {
    id: &'static str,
    on_click: Handler,
    tooltip: Option<&'static str>,
}

impl CloseButton {
    pub fn new(id: &'static str, on_click: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Self {
            id,
            on_click: Rc::new(on_click),
            tooltip: None,
        }
    }

    pub fn tooltip(mut self, text: &'static str) -> Self {
        self.tooltip = Some(text);
        self
    }
}

impl RenderOnce for CloseButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let focus_handle = use_focus_handle(self.id, "focus", window, cx);
        let is_ringed = is_ring_visible(&focus_handle, window);
        let (id, on_click) = (self.id, self.on_click);
        let (hover_bg, hover_text) = (theme.bg_inset, theme.text_primary);
        div()
            .id(id)
            .debug_selector(move || id.into())
            .group(id)
            .relative()
            .track_focus(&focus_handle)
            .size_8()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .cursor_pointer()
            .hover(move |style| style.bg(hover_bg))
            .when_some(self.tooltip, |this, text| {
                this.tooltip(move |window, cx| new_tooltip(text).build(window, cx))
            })
            .on_click(move |_, window, cx| on_click(window, cx))
            .child(
                svg()
                    .path("icons/x.svg")
                    .size(px(18.))
                    .text_color(theme.text_muted)
                    .group_hover(id, move |style| style.text_color(hover_text)),
            )
            .children(is_ringed.then(|| render_focus_ring(0., 16., &theme)))
    }
}

#[derive(IntoElement)]
pub struct ModalHeader {
    title: &'static str,
    close: CloseButton,
}

impl ModalHeader {
    pub fn new(title: &'static str, close: CloseButton) -> Self {
        Self { title, close }
    }
}

impl RenderOnce for ModalHeader {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        div()
            .flex()
            .items_center()
            .justify_between()
            .px_6()
            .pt_6()
            .pb_4()
            .child(
                div()
                    .text_size(px(18.))
                    .font_weight(TypeRole::TitleLarge.emphasized_weight())
                    .text_color(theme.text_primary)
                    .child(self.title),
            )
            .child(self.close)
    }
}
