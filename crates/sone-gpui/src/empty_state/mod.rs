use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::{DerivedTheme, TypeRole};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EmptySize {
    Large,
    Medium,
    Compact,
}

#[derive(IntoElement)]
pub struct EmptyState {
    title: SharedString,
    message: Option<SharedString>,
    icon: Option<&'static str>,
    action: Option<AnyElement>,
    selector: Option<&'static str>,
    size: EmptySize,
    is_filling: bool,
}

impl EmptyState {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            message: None,
            icon: None,
            action: None,
            selector: None,
            size: EmptySize::Medium,
            is_filling: false,
        }
    }

    pub fn size(mut self, size: EmptySize) -> Self {
        self.size = size;
        self
    }

    pub fn message(mut self, message: impl Into<SharedString>) -> Self {
        self.message = Some(message.into());
        self
    }

    pub fn icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }

    pub fn selector(mut self, selector: &'static str) -> Self {
        self.selector = Some(selector);
        self
    }

    pub fn fill(mut self) -> Self {
        self.is_filling = true;
        self
    }
}

impl RenderOnce for EmptyState {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let size = self.size;
        let (icon_size, icon_gap) = match size {
            EmptySize::Large => (48., px(16.)),
            _ => (40., px(12.)),
        };
        let icon = self.icon.map(|path| {
            svg()
                .path(path)
                .size(px(icon_size))
                .mb(icon_gap)
                .text_color(theme.text_disabled)
        });
        let title = match size {
            EmptySize::Large => div()
                .text_size(px(18.))
                .line_height(px(28.))
                .font_weight(TypeRole::TitleMedium.emphasized_weight())
                .text_color(theme.text_primary),
            _ => div()
                .text_size(px(14.))
                .font_weight(TypeRole::BodyMedium.weight())
                .text_color(theme.text_muted),
        };
        let message = self.message.map(|message| match size {
            EmptySize::Large => div()
                .mt_2()
                .max_w(px(448.))
                .text_size(px(14.))
                .line_height(px(20.))
                .text_color(theme.text_muted)
                .child(message),
            _ => div()
                .mt_1()
                .text_size(px(12.))
                .font_weight(TypeRole::BodySmall.weight())
                .text_color(theme.text_faint)
                .child(message),
        });
        div()
            .when_some(self.selector, |this, selector| {
                this.debug_selector(|| selector.into())
            })
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .map(|this| match (self.is_filling, size) {
                (true, _) => this.size_full().justify_center().px_8(),
                (_, EmptySize::Large) => this.py_16(),
                (_, EmptySize::Medium) => this.py_12(),
                (_, EmptySize::Compact) => this.w_full().px_3().py_8(),
            })
            .children(icon)
            .child(title.child(self.title))
            .children(message)
            .children(self.action)
    }
}
