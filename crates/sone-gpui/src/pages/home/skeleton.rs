use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{Home, HomeTab};
use crate::appearance::DerivedTheme;
use crate::pages::page::{animate_pulse, render_skeleton_bar};

const SKELETON_PILL_WIDTHS: [f32; 3] = [64., 88., 76.];

fn render_card_skeleton(theme: &DerivedTheme) -> AnyElement {
    div()
        .w(px(160.))
        .flex_shrink_0()
        .child(animate_pulse(
            div()
                .w_full()
                .h(px(160.))
                .rounded_md()
                .mb_2()
                .bg(theme.bg_surface_hover),
        ))
        .child(render_skeleton_bar(
            relative(0.75),
            16.,
            theme.bg_surface_hover,
        ))
        .child(div().h(px(4.)))
        .child(render_skeleton_bar(
            relative(0.5),
            12.,
            theme.bg_surface_hover,
        ))
        .into_any_element()
}

pub fn render_section_skeletons(theme: &DerivedTheme, count: usize) -> Div {
    div().children((0..count).map(|_| {
        div()
            .mb_8()
            .child(div().mb_4().child(render_skeleton_bar(
                px(192.).into(),
                28.,
                theme.bg_surface_hover,
            )))
            .child(
                div()
                    .flex()
                    .gap(px(16.))
                    .overflow_hidden()
                    .children((0..10).map(|_| render_card_skeleton(theme))),
            )
    }))
}

pub fn render_loading(
    theme: &DerivedTheme,
    tabs: &[HomeTab],
    active_slug: &str,
    cx: &mut Context<Home>,
) -> AnyElement {
    let pills = if tabs.is_empty() {
        div()
            .flex()
            .gap_2()
            .mb_10()
            .children(SKELETON_PILL_WIDTHS.map(|width| {
                animate_pulse(
                    div()
                        .w(px(width))
                        .h(px(36.))
                        .rounded_full()
                        .bg(theme.bg_surface_hover.alpha(0.6)),
                )
            }))
    } else {
        super::tabs::render_tabs(tabs, active_slug, 40., theme, cx)
    };
    div()
        .child(pills)
        .when(active_slug == "static", |this| {
            this.child(
                div()
                    .mb_10()
                    .grid()
                    .grid_cols(3)
                    .gap_3()
                    .children((0..8).map(|_| {
                        animate_pulse(
                            div()
                                .h(px(56.))
                                .rounded(px(4.))
                                .bg(theme.bg_surface_hover.alpha(0.4)),
                        )
                    })),
            )
        })
        .child(render_section_skeletons(theme, 3))
        .into_any_element()
}
