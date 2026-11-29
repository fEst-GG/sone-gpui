use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::AppearanceTab;
use crate::appearance::{derive_theme, DerivedTheme, TypeRole, PRESET_THEMES};

const COLUMNS: u16 = 5;
const TILE_HEIGHT: f32 = 52.;

impl AppearanceTab {
    pub(super) fn render_presets(&self, _: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        div()
            .grid()
            .grid_cols(COLUMNS)
            .gap(px(10.))
            .children(PRESET_THEMES.iter().enumerate().map(|(index, preset)| {
                let is_active = self.accent.eq_ignore_ascii_case(preset.accent)
                    && self.background.eq_ignore_ascii_case(preset.bg_base);
                let derived = derive_theme(preset.accent, preset.bg_base);
                let accent = derived.accent;
                let ring = is_active.then(|| {
                    vec![BoxShadow {
                        color: accent.into(),
                        offset: point(px(0.), px(0.)),
                        blur_radius: px(0.),
                        spread_radius: px(1.5),
                        inset: false,
                    }]
                });
                div()
                    .id(("theme-preset", index))
                    .debug_selector(move || format!("theme-preset-{index}"))
                    .relative()
                    .h(px(TILE_HEIGHT))
                    .flex()
                    .flex_col()
                    .justify_between()
                    .px(px(11.))
                    .py(px(9.))
                    .rounded(px(10.))
                    .bg(derived.bg_surface)
                    .border_1()
                    .border_color(derived.border_subtle)
                    .cursor_pointer()
                    .when_some(ring, |this, ring| this.shadow(ring))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.choose(preset.accent, preset.bg_base, window, cx)
                    }))
                    .child(
                        div()
                            .flex()
                            .gap(px(6.))
                            .child(div().size(px(15.)).rounded_full().bg(derived.accent))
                            .child(
                                div()
                                    .size(px(15.))
                                    .rounded_full()
                                    .bg(derived.bg_base)
                                    .border_1()
                                    .border_color(derived.border_subtle),
                            ),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(11.))
                            .line_height(px(11.))
                            .font_weight(TypeRole::LabelLarge.weight())
                            .text_color(derived.text_primary)
                            .child(preset.name),
                    )
                    .when(is_active, |this| {
                        this.child(
                            div()
                                .debug_selector(|| "theme-active-check".into())
                                .absolute()
                                .top(px(6.))
                                .right(px(6.))
                                .size(px(15.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .bg(derived.accent)
                                .child(
                                    svg()
                                        .path("icons/check.svg")
                                        .size(px(9.))
                                        .text_color(derived.on_accent),
                                ),
                        )
                    })
            }))
    }
}
