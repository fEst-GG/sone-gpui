use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::Handler;
use crate::appearance::{is_ring_visible, render_focus_ring};
use crate::appearance::{DerivedTheme, TypeRole};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Quiet,
    Outlined,
    Accent,
}

#[derive(IntoElement)]
pub struct ActionButton {
    id: &'static str,
    label: &'static str,
    kind: ButtonKind,
    is_autofocused: bool,
    is_compact: bool,
    on_click: Handler,
}

impl ActionButton {
    pub fn new(id: &'static str, label: &'static str, kind: ButtonKind, on_click: Handler) -> Self {
        Self {
            id,
            label,
            kind,
            is_autofocused: false,
            is_compact: false,
            on_click,
        }
    }

    pub fn compact(mut self) -> Self {
        self.is_compact = true;
        self
    }

    pub fn autofocused(mut self) -> Self {
        self.is_autofocused = true;
        self
    }
}

impl RenderOnce for ActionButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let id = self.id;
        let key = SharedString::from(format!("{id}-focus"));
        let is_autofocused = self.is_autofocused;
        let focus_handle = window
            .use_keyed_state(key, cx, |window, cx| {
                let handle = cx.focus_handle().tab_stop(true);
                if is_autofocused {
                    window.focus(&handle, cx);
                }
                handle
            })
            .read(cx)
            .clone();
        let is_ringed = is_ring_visible(&focus_handle, window);
        let on_click = self.on_click;
        let is_outlined = self.kind == ButtonKind::Outlined;
        let base = div()
            .id(id)
            .debug_selector(move || id.to_string())
            .relative()
            .when(!is_outlined, |this| {
                this.px_4()
                    .py_2()
                    .rounded_lg()
                    .text_size(px(14.))
                    .line_height(px(20.))
            })
            .when(is_outlined, |this| {
                this.px_3()
                    .when(self.is_compact, |this| this.py_1())
                    .when(!self.is_compact, |this| this.py_2())
                    .rounded_md()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .border_1()
            })
            .font_weight(TypeRole::LabelLarge.weight())
            .track_focus(&focus_handle);
        let styled = match self.kind {
            ButtonKind::Quiet => {
                let (hover_text, hover_bg) = (theme.text_primary, theme.hl_med);
                base.text_color(theme.text_secondary)
                    .hover(move |style| style.text_color(hover_text).bg(hover_bg))
            }
            ButtonKind::Outlined => {
                let (hover_text, hover_border) = (theme.text_primary, theme.accent.alpha(0.5));
                base.text_color(theme.text_secondary)
                    .border_color(theme.border_subtle)
                    .hover(move |style| style.text_color(hover_text).border_color(hover_border))
            }
            ButtonKind::Accent => {
                let hover_bg = theme.accent_hover;
                base.bg(theme.accent)
                    .text_color(theme.on_accent)
                    .hover(move |style| style.bg(hover_bg))
            }
        };
        styled
            .on_click(move |_, window, cx| on_click(window, cx))
            .child(self.label)
            .children(is_ringed.then(|| render_focus_ring(0., 8., &theme)))
    }
}
