use std::rc::Rc;

use gpui_kit::base::ElementExt;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::{DerivedTheme, TypeRole};
use crate::menu::render_spinner;

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
type PrepaintHandler = Box<dyn FnOnce(Bounds<Pixels>, &mut Window, &mut App)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowTone {
    Normal,
    Accent,
    Danger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowSize {
    Regular,
    Compact,
}

pub fn render_menu_panel(theme: &DerivedTheme) -> Div {
    div()
        .bg(theme.bg_surface)
        .rounded_xl()
        .border_1()
        .border_color(theme.border_popover)
        .shadow_2xl()
        .overflow_hidden()
        .flex()
        .flex_col()
        .occlude()
}

pub fn render_menu_divider(theme: &DerivedTheme) -> Div {
    div().my_1().border_t_1().border_color(theme.bg_inset)
}

pub fn render_menu_heading(label: &'static str, theme: &DerivedTheme) -> Div {
    div()
        .px_3()
        .pt_1()
        .text_size(px(11.))
        .font_weight(TypeRole::LabelSmall.weight())
        .text_color(theme.text_faint)
        .child(label)
}

#[derive(IntoElement)]
pub struct MenuRow {
    id: ElementId,
    label: SharedString,
    icon: Option<&'static str>,
    size: RowSize,
    tone: RowTone,
    selector: Option<String>,
    is_selected: bool,
    is_highlighted: bool,
    is_disabled: bool,
    is_busy: bool,
    opacity: Option<f32>,
    has_submenu: bool,
    accessory: Option<AnyElement>,
    on_click: Option<ClickHandler>,
    on_prepaint: Option<PrepaintHandler>,
}

impl MenuRow {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            size: RowSize::Regular,
            tone: RowTone::Normal,
            selector: None,
            is_selected: false,
            is_highlighted: false,
            is_disabled: false,
            is_busy: false,
            opacity: None,
            has_submenu: false,
            accessory: None,
            on_click: None,
            on_prepaint: None,
        }
    }

    pub fn icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn size(mut self, size: RowSize) -> Self {
        self.size = size;
        self
    }

    pub fn tone(mut self, tone: RowTone) -> Self {
        self.tone = tone;
        self
    }

    pub fn selector(mut self, selector: impl Into<String>) -> Self {
        self.selector = Some(selector.into());
        self
    }

    pub fn with_selected(mut self, is_selected: bool) -> Self {
        self.is_selected = is_selected;
        self
    }

    pub fn with_highlighted(mut self, is_highlighted: bool) -> Self {
        self.is_highlighted = is_highlighted;
        self
    }

    pub fn with_disabled(mut self, is_disabled: bool) -> Self {
        self.is_disabled = is_disabled;
        self
    }

    pub fn with_busy(mut self, is_busy: bool) -> Self {
        self.is_busy = is_busy;
        self
    }

    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = Some(opacity);
        self
    }

    pub fn submenu(mut self, has_submenu: bool) -> Self {
        self.has_submenu = has_submenu;
        self
    }

    pub fn accessory(mut self, accessory: impl IntoElement) -> Self {
        self.accessory = Some(accessory.into_any_element());
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    pub fn on_prepaint(
        mut self,
        handler: impl FnOnce(Bounds<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_prepaint = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for MenuRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let (text, hover_text) = match (self.tone, self.is_selected) {
            (RowTone::Danger, _) => (theme.error, theme.error),
            (_, true) => (theme.accent, theme.accent),
            _ => (theme.text_secondary, theme.text_primary),
        };
        let icon_color = match self.tone {
            RowTone::Danger => theme.error,
            RowTone::Accent => theme.accent,
            RowTone::Normal => theme.text_muted,
        };
        let hover_background = theme.hl_faint;
        let (font_size, line_height, icon_size, weight) = match self.size {
            RowSize::Regular => (14., 21., 18., TypeRole::BodyMedium.weight()),
            RowSize::Compact => (13., 18., 16., TypeRole::LabelMedium.weight()),
        };
        div()
            .id(self.id)
            .w_full()
            .flex()
            .items_center()
            .map(|this| match self.size {
                RowSize::Regular => this.gap_3().px_4().py(px(10.)),
                RowSize::Compact => this.gap_2().px_3().py(px(6.)),
            })
            .text_size(px(font_size))
            .line_height(px(line_height))
            .font_weight(weight)
            .text_color(text)
            .map(|this| match self.is_disabled {
                true => this.opacity(0.4).cursor_default(),
                false => this
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover_background).text_color(hover_text)),
            })
            .when_some(self.opacity, |this, opacity| this.opacity(opacity))
            .when(self.is_highlighted, |this| {
                this.bg(hover_background).text_color(hover_text)
            })
            .when_some(self.selector, |this, selector| {
                this.debug_selector(|| selector)
            })
            .when_some(self.on_prepaint, |this, handler| this.on_prepaint(handler))
            .when_some(
                self.on_click.filter(|_| !self.is_disabled),
                |this, handler| this.on_click(move |event, window, cx| handler(event, window, cx)),
            )
            .when(self.is_busy, |this| {
                this.child(render_spinner(icon_size, &theme))
            })
            .when(!self.is_busy, |this| {
                this.when_some(self.icon, |this, icon| {
                    this.child(
                        svg()
                            .path(icon)
                            .size(px(icon_size))
                            .flex_shrink_0()
                            .text_color(icon_color),
                    )
                })
            })
            .child(div().flex_1().min_w_0().child(self.label))
            .when(self.has_submenu, |this| {
                this.child(
                    svg()
                        .path("icons/chevron-right.svg")
                        .size(px(16.))
                        .flex_shrink_0()
                        .text_color(theme.text_muted),
                )
            })
            .children(self.accessory)
    }
}

#[cfg(test)]
mod tests;
