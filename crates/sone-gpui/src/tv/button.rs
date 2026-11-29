use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::focus::{FocusRing, FocusTarget};
use crate::appearance::{DerivedTheme, TypeRole};

const HEIGHT_PX: f32 = 56.;
const ICON_SIZE_PX: f32 = 24.;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonStyle {
    Plain,
    Primary,
    Active,
}

pub fn render_button(
    ring: &FocusRing,
    id: impl Into<SharedString>,
    icon: Option<&'static str>,
    label: Option<SharedString>,
    style: ButtonStyle,
    theme: &DerivedTheme,
) -> FocusTarget {
    let (background, foreground) = match style {
        ButtonStyle::Primary => (theme.accent, theme.on_accent),
        ButtonStyle::Active => (theme.bg_button, theme.accent),
        ButtonStyle::Plain => (theme.bg_button, theme.text_primary),
    };
    let has_label = label.is_some();
    let content = div()
        .h(px(HEIGHT_PX))
        .min_w(px(HEIGHT_PX))
        .when(has_label, |this| this.px_6())
        .flex()
        .items_center()
        .justify_center()
        .gap_3()
        .rounded_full()
        .bg(background)
        .text_color(foreground)
        .text_size(px(18.))
        .font_weight(TypeRole::LabelLarge.emphasized_weight())
        .when_some(icon, |this, icon| {
            this.child(
                svg()
                    .path(icon)
                    .size(px(ICON_SIZE_PX))
                    .text_color(foreground),
            )
        })
        .when_some(label, |this, label| this.child(label));
    FocusTarget::new(ring, id, content).rounded(px(HEIGHT_PX / 2.))
}

pub fn render_load_failure(
    ring: &FocusRing,
    message: &str,
    theme: &DerivedTheme,
    on_retry: impl Fn(&mut App) + 'static,
) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap_6()
        .pt(px(120.))
        .child(div().text_size(px(20.)).child(message.to_string()))
        .child(
            render_button(
                ring,
                "tv-retry",
                None,
                Some("Retry".into()),
                ButtonStyle::Primary,
                theme,
            )
            .with_default(true)
            .on_press(move |_, cx| on_retry(cx)),
        )
}
