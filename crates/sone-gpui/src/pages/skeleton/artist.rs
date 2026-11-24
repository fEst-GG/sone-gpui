use gpui_kit::*;

use super::{render_actions, render_bar, render_card_row, render_hero, render_section_title};
use crate::appearance::DerivedTheme;
use crate::pages::page::{render_page_container, render_page_root};

const TRACK_ROW_COUNT: usize = 5;
const CARD_COUNT: usize = 10;

fn render_hero_content(theme: &DerivedTheme) -> Div {
    div()
        .child(
            div()
                .max_w(px(820.))
                .child(render_bar(theme, relative(0.45), 56., px(8.)))
                .child(
                    div()
                        .mt_4()
                        .child(render_bar(theme, px(96.), 16., px(999.))),
                )
                .child(
                    div()
                        .mt_4()
                        .child(render_bar(theme, relative(0.6), 16., px(999.))),
                )
                .child(
                    div()
                        .mt(px(12.))
                        .child(render_bar(theme, px(112.), 14., px(999.))),
                ),
        )
        .child(
            div()
                .mt_6()
                .flex()
                .items_end()
                .justify_between()
                .gap_6()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(render_bar(theme, px(128.), 48., px(999.)))
                        .child(render_bar(theme, px(144.), 48., px(999.))),
                )
                .child(render_actions(theme, 4, 28.)),
        )
}

fn render_track_rows(theme: &DerivedTheme) -> Div {
    let bar = |width: Length, height: f32| render_bar(theme, width, height, px(4.));
    div()
        .px_8()
        .pb_6()
        .child(
            div()
                .mb_4()
                .flex()
                .items_center()
                .justify_between()
                .child(bar(px(160.).into(), 24.))
                .child(render_bar(theme, px(64.), 14., px(999.))),
        )
        .children((0..TRACK_ROW_COUNT).map(|index| {
            div()
                .debug_selector(move || format!("skeleton-artist-track-{index}"))
                .flex()
                .items_center()
                .gap_4()
                .px_4()
                .py(px(10.))
                .child(
                    div()
                        .w(px(36.))
                        .flex_shrink_0()
                        .flex()
                        .justify_end()
                        .child(bar(px(20.).into(), 16.)),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(bar(px(40.).into(), 40.))
                        .child(bar(relative(0.55).into(), 14.)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(140.))
                        .child(bar(relative(0.45).into(), 12.)),
                )
                .child(
                    div()
                        .w(px(72.))
                        .flex_shrink_0()
                        .flex()
                        .justify_end()
                        .child(bar(px(40.).into(), 12.)),
                )
        }))
}

pub fn render_artist_skeleton(theme: &DerivedTheme) -> Div {
    render_page_root(theme)
        .child(render_hero(theme, render_hero_content(theme)))
        .child(
            render_page_container()
                .child(render_track_rows(theme))
                .child(
                    div()
                        .px_8()
                        .pb_8()
                        .child(render_section_title(theme, 144., 24., px(8.)))
                        .child(render_card_row(theme, "skeleton-artist-card", CARD_COUNT)),
                ),
        )
}
