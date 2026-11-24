mod artist;
mod detail;
mod profile;
mod search;

use gpui_kit::*;

pub use artist::render_artist_skeleton;
pub use detail::{render_detail_skeleton, DetailKind};
pub use profile::render_profile_skeleton;
pub use search::render_search_skeleton;

use super::page::animate_pulse;
use crate::appearance::DerivedTheme;

const CARD_WIDTH: f32 = 160.;
const HERO_HEIGHT: f32 = 480.;

fn render_bar(
    theme: &DerivedTheme,
    width: impl Into<Length> + Clone,
    height: f32,
    radius: Pixels,
) -> AnyElement {
    animate_pulse(
        div()
            .w(width)
            .h(px(height))
            .flex_shrink_0()
            .rounded(radius)
            .bg(theme.hl_med),
    )
}

fn render_actions(theme: &DerivedTheme, count: usize, gap: f32) -> Div {
    div()
        .flex()
        .items_end()
        .gap(px(gap))
        .children((0..count).map(|_| {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_2()
                .child(render_bar(theme, px(24.), 24., px(4.)))
                .child(render_bar(theme, px(48.), 10., px(999.)))
        }))
}

fn render_hero(theme: &DerivedTheme, content: Div) -> Div {
    div()
        .relative()
        .w_full()
        .h(px(HERO_HEIGHT))
        .overflow_hidden()
        .flex()
        .items_end()
        .mb_8()
        .child(animate_pulse(div().absolute().inset_0().bg(theme.hl_faint)))
        .child(
            super::page::render_page_container()
                .relative()
                .child(div().px_8().pb_6().child(content)),
        )
}

fn render_card(theme: &DerivedTheme, selector: String) -> Div {
    div()
        .debug_selector(move || selector.clone())
        .w(px(CARD_WIDTH))
        .flex_shrink_0()
        .p_3()
        .child(animate_pulse(
            div()
                .w_full()
                .h(px(CARD_WIDTH - 24.))
                .rounded_md()
                .mb_3()
                .bg(theme.hl_med),
        ))
        .child(
            div()
                .mb_2()
                .child(render_bar(theme, relative(0.75), 14., px(4.))),
        )
        .child(render_bar(theme, relative(0.5), 12., px(4.)))
}

fn render_section_title(theme: &DerivedTheme, width: f32, height: f32, radius: Pixels) -> Div {
    div()
        .mb_4()
        .child(render_bar(theme, px(width), height, radius))
}

fn render_card_row(theme: &DerivedTheme, prefix: &str, count: usize) -> Div {
    div()
        .flex()
        .gap(px(16.))
        .overflow_hidden()
        .children((0..count).map(|index| render_card(theme, format!("{prefix}-{index}"))))
}
