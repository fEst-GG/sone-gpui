use gpui_kit::*;

use super::render_bar;
use crate::appearance::DerivedTheme;
use crate::pages::item_grid::measure_grid_card_width;
use crate::pages::page::{animate_pulse, render_page_container, render_page_root};

const TAB_COUNT: usize = 6;
const TRACK_ROW_COUNT: usize = 5;
const CARD_COUNT: usize = 6;
const GRID_WIDTH: f32 = 1000.;

fn render_tabs(theme: &DerivedTheme) -> Div {
    div()
        .pb_6()
        .flex()
        .items_center()
        .gap_2()
        .children((0..TAB_COUNT).map(|index| {
            div()
                .debug_selector(move || format!("skeleton-search-tab-{index}"))
                .child(render_bar(
                    theme,
                    px(if index == 0 { 96. } else { 80. }),
                    32.,
                    px(999.),
                ))
        }))
}

fn render_tracks(theme: &DerivedTheme) -> Div {
    let bar = |width: Length, height: f32| render_bar(theme, width, height, px(4.));
    div()
        .mb_8()
        .child(div().mb_3().child(render_bar(theme, px(80.), 20., px(8.))))
        .children((0..TRACK_ROW_COUNT).map(|index| {
            div()
                .debug_selector(move || format!("skeleton-search-track-{index}"))
                .flex()
                .items_center()
                .gap_4()
                .px_3()
                .py(px(10.))
                .child(bar(px(20.).into(), 16.))
                .child(bar(px(40.).into(), 40.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(bar(relative(0.4).into(), 14.))
                        .child(bar(relative(0.22).into(), 12.)),
                )
                .child(bar(relative(0.15).into(), 12.))
                .child(bar(px(40.).into(), 12.))
        }))
}

fn render_grid(
    theme: &DerivedTheme,
    prefix: &'static str,
    title_width: f32,
    is_round: bool,
) -> Div {
    let width = measure_grid_card_width(GRID_WIDTH);
    let image_size = (width - 24.).max(0.);
    let radius = if is_round { px(image_size) } else { px(6.) };
    let (title, subtitle) = if is_round { (0.6, 0.3) } else { (0.7, 0.5) };
    div()
        .child(
            div()
                .mb_3()
                .child(render_bar(theme, px(title_width), 20., px(8.))),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_5()
                .children((0..CARD_COUNT).map(|index| {
                    let card = div()
                        .debug_selector(move || format!("{prefix}-{index}"))
                        .w(px(width))
                        .p_3()
                        .child(animate_pulse(
                            div()
                                .size(px(image_size))
                                .rounded(radius)
                                .mb_3()
                                .bg(theme.hl_med),
                        ))
                        .child(
                            div()
                                .mb_2()
                                .child(render_bar(theme, relative(title), 14., px(4.))),
                        )
                        .child(render_bar(theme, relative(subtitle), 12., px(4.)));
                    if is_round {
                        card.flex().flex_col().items_center()
                    } else {
                        card
                    }
                })),
        )
}

pub fn render_search_skeleton(theme: &DerivedTheme) -> Div {
    render_page_root(theme).child(
        render_page_container()
            .px_6()
            .py_6()
            .child(render_tabs(theme))
            .child(render_tracks(theme))
            .child(render_grid(theme, "skeleton-search-album", 96., false).mb_8())
            .child(render_grid(theme, "skeleton-search-artist", 80., true)),
    )
}
