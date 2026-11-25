use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::{DerivedTheme, TypeRole};

const DISABLED_OPACITY: f32 = 0.45;
const CARD_SHADOW_HEIGHT: f32 = 10.;

#[derive(IntoElement)]
pub struct SettingRow {
    id: &'static str,
    title: AnyElement,
    subtitle: Option<SharedString>,
    control: Option<AnyElement>,
    disabled_reason: Option<SharedString>,
}

impl SettingRow {
    pub fn new(id: &'static str, title: impl IntoElement) -> Self {
        Self {
            id,
            title: title.into_any_element(),
            subtitle: None,
            control: None,
            disabled_reason: None,
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<SharedString>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn control(mut self, control: impl IntoElement) -> Self {
        self.control = Some(control.into_any_element());
        self
    }

    pub fn disabled(mut self, reason: Option<SharedString>) -> Self {
        self.disabled_reason = reason;
        self
    }
}

impl RenderOnce for SettingRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let id = self.id;
        div()
            .id(id)
            .debug_selector(move || format!("setting-row-{id}"))
            .flex()
            .items_center()
            .gap(px(14.))
            .px_4()
            .py_3()
            .when_some(self.disabled_reason, |this, reason| {
                this.opacity(DISABLED_OPACITY)
                    .tooltip(move |window, cx| Tooltip::new(reason.clone()).build(window, cx))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(13.5))
                            .font_weight(TypeRole::TitleMedium.weight())
                            .text_color(theme.text_primary)
                            .child(self.title),
                    )
                    .when_some(self.subtitle, |this, subtitle| {
                        this.child(
                            div()
                                .mt(px(2.))
                                .text_size(px(11.5))
                                .font_weight(TypeRole::BodyMedium.weight())
                                .text_color(theme.text_muted)
                                .child(subtitle),
                        )
                    }),
            )
            .children(self.control)
    }
}

#[derive(IntoElement)]
pub struct SettingGroup {
    rows: Vec<AnyElement>,
    has_inset_shadow: bool,
}

impl SettingGroup {
    pub fn new() -> Self {
        Self {
            rows: Vec::new(),
            has_inset_shadow: false,
        }
    }

    pub fn inset_shadow(mut self) -> Self {
        self.has_inset_shadow = true;
        self
    }

    pub fn child(mut self, row: impl IntoElement) -> Self {
        self.rows.push(row.into_any_element());
        self
    }
}

impl RenderOnce for SettingGroup {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        div()
            .relative()
            .rounded(px(14.))
            .bg(theme.bg_surface)
            .border_1()
            .border_color(theme.border_subtle)
            .overflow_hidden()
            .children(self.rows.into_iter().enumerate().map(|(index, row)| {
                div()
                    .when(index > 0, |this| {
                        this.border_t_1().border_color(theme.border_subtle)
                    })
                    .child(row)
            }))
            .when(self.has_inset_shadow, |this| {
                this.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(px(CARD_SHADOW_HEIGHT))
                        .bg(linear_gradient(
                            180.,
                            linear_color_stop(black().opacity(0.32), 0.),
                            linear_color_stop(black().opacity(0.), 1.),
                        )),
                )
            })
    }
}
