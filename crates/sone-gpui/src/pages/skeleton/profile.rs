use gpui_kit::*;

use super::{render_actions, render_bar, render_card_row, render_hero, render_section_title};
use crate::appearance::DerivedTheme;
use crate::pages::page::{render_page_container, render_page_root};

const CARD_COUNT: usize = 8;
const SOCIAL_COUNT: usize = 2;

fn render_hero_content(theme: &DerivedTheme) -> Div {
    div()
        .child(render_bar(theme, relative(0.4), 56., px(8.)))
        .child(
            div()
                .mt(px(20.))
                .child(render_bar(theme, px(176.), 16., px(999.))),
        )
        .child(
            div()
                .mt_4()
                .child(render_bar(theme, px(96.), 32., px(999.))),
        )
        .child(div().mt_6().child(render_actions(theme, 2, 28.)))
}

fn render_socials(theme: &DerivedTheme) -> Div {
    div()
        .px_8()
        .pb_8()
        .child(render_section_title(theme, 96., 24., px(8.)))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_3()
                .children((0..SOCIAL_COUNT).map(|index| {
                    div()
                        .debug_selector(move || format!("skeleton-profile-social-{index}"))
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(render_bar(theme, px(20.), 20., px(4.)))
                        .child(render_bar(theme, px(80.), 14., px(999.)))
                })),
        )
}

pub fn render_profile_skeleton(theme: &DerivedTheme) -> Div {
    render_page_root(theme)
        .child(render_hero(theme, render_hero_content(theme)))
        .child(
            render_page_container()
                .child(
                    div()
                        .px_8()
                        .pb_8()
                        .child(render_section_title(theme, 176., 24., px(8.)))
                        .child(render_card_row(theme, "skeleton-profile-card", CARD_COUNT)),
                )
                .child(render_socials(theme)),
        )
}
