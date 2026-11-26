#[cfg(test)]
mod tests;

use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::{DerivedTheme, TypeRole};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    Secondary,
    Accent,
    Soft,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonSize {
    Small,
    Medium,
    Large,
}

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    icon: Option<&'static str>,
    variant: ButtonVariant,
    size: ButtonSize,
    selector: Option<String>,
    has_shadow: bool,
    is_active: bool,
    tooltip: Option<SharedString>,
    on_click: Option<ClickHandler>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            variant: ButtonVariant::Primary,
            size: ButtonSize::Medium,
            selector: None,
            has_shadow: false,
            is_active: false,
            tooltip: None,
            on_click: None,
        }
    }

    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }

    pub fn icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn selector(mut self, selector: impl Into<String>) -> Self {
        self.selector = Some(selector.into());
        self
    }

    pub fn shadow(mut self) -> Self {
        self.has_shadow = true;
        self
    }

    pub fn with_active(mut self, is_active: bool) -> Self {
        self.is_active = is_active;
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        self.build(&theme)
    }
}

impl Button {
    pub fn build(self, theme: &DerivedTheme) -> Stateful<Div> {
        let (text_size, icon_size, weight, padding_y) = match self.size {
            ButtonSize::Small => (12., 14., TypeRole::LabelMedium.emphasized_weight(), 10.),
            ButtonSize::Medium => (14., 18., TypeRole::LabelLarge.emphasized_weight(), 8.),
            ButtonSize::Large => (14., 18., TypeRole::LabelLarge.emphasized_weight(), 10.),
        };
        let padding_x = if self.size == ButtonSize::Small {
            16.
        } else {
            24.
        };
        let text_color = match self.variant {
            _ if self.is_active => theme.accent,
            ButtonVariant::Primary => theme.bg_base,
            ButtonVariant::Secondary => theme.text_secondary,
            ButtonVariant::Accent => theme.on_accent,
            ButtonVariant::Soft => theme.text_primary,
        };
        let selector = self.selector;
        let (hover_accent, hover_text) = (theme.accent_hover, theme.text_primary);
        let (hover_border, hover_soft) = (theme.accent.alpha(0.5), theme.bg_button.alpha(0.6));
        div()
            .id(self.id)
            .when_some(selector, |this, selector| {
                this.debug_selector(move || selector)
            })
            .flex()
            .items_center()
            .justify_center()
            .gap_2()
            .px(px(padding_x))
            .py(px(padding_y))
            .rounded_full()
            .cursor_pointer()
            .text_size(px(text_size))
            .font_weight(weight)
            .text_color(text_color)
            .map(|this| match self.variant {
                ButtonVariant::Primary => this
                    .bg(theme.text_primary)
                    .hover(|style| style.opacity(0.9)),
                ButtonVariant::Secondary => this
                    .border_1()
                    .border_color(theme.border_subtle)
                    .hover(move |style| style.border_color(hover_border).text_color(hover_text)),
                ButtonVariant::Accent => this
                    .bg(theme.accent)
                    .hover(move |style| style.bg(hover_accent)),
                ButtonVariant::Soft => this
                    .bg(theme.bg_button.alpha(0.4))
                    .hover(move |style| style.bg(hover_soft)),
            })
            .when(self.has_shadow, |this| this.shadow_lg())
            .when_some(self.tooltip, |this, tooltip| {
                this.tooltip(move |window, cx| {
                    crate::appearance::new_tooltip(tooltip.clone()).build(window, cx)
                })
            })
            .when_some(self.icon, |this, icon| {
                this.child(svg().path(icon).size(px(icon_size)).text_color(text_color))
            })
            .child(self.label)
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
    }
}
