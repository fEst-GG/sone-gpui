use gpui_kit::*;

use super::sample::Sample;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{ImageKind, TidalImage};

const PRESENCE_RED: u32 = 0xf23f43;
const PRESENCE_GREEN: u32 = 0x1ed760;
const COVER_SIZE: f32 = 60.;
const AVATAR_SIZE: f32 = 40.;

pub(super) fn render_label(text: &'static str, theme: &DerivedTheme) -> Div {
    div()
        .pt_4()
        .pb_2()
        .text_size(px(10.))
        .font_weight(TypeRole::LabelLarge.emphasized_weight())
        .text_color(theme.text_faint)
        .child(text.to_uppercase())
}

pub(super) fn render_server_row(
    user_name: SharedString,
    status: &str,
    theme: &DerivedTheme,
) -> Div {
    div()
        .debug_selector(|| "discord-server-row".into())
        .flex()
        .items_center()
        .gap(px(11.))
        .px(px(13.))
        .py_2p5()
        .rounded(px(11.))
        .bg(theme.bg_inset)
        .border_1()
        .border_color(theme.border_subtle)
        .child(
            div()
                .relative()
                .size(px(AVATAR_SIZE))
                .flex_shrink_0()
                .rounded_full()
                .bg(linear_gradient(
                    135.,
                    linear_color_stop(theme.accent, 0.),
                    linear_color_stop(theme.accent.alpha(0.4), 1.),
                ))
                .child(
                    div()
                        .absolute()
                        .left(px(-1.))
                        .bottom(px(-1.))
                        .size(px(14.))
                        .rounded_full()
                        .bg(rgb(PRESENCE_RED))
                        .border_color(theme.bg_inset)
                        .border_3(),
                ),
        )
        .child(
            div()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(TypeRole::LabelLarge.emphasized_weight())
                        .text_color(theme.text_primary)
                        .child(user_name),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .mt(px(1.))
                        .min_w_0()
                        .text_size(px(12.))
                        .text_color(theme.text_muted)
                        .child(
                            svg()
                                .path("icons/music.svg")
                                .size(px(13.))
                                .flex_shrink_0()
                                .text_color(rgb(PRESENCE_GREEN)),
                        )
                        .child(
                            div()
                                .debug_selector(|| "discord-server-status".into())
                                .truncate()
                                .child(status.to_string()),
                        ),
                ),
        )
}

pub(super) fn render_profile_card(sample: &Sample, status: &str, theme: &DerivedTheme) -> Div {
    let cover = match &sample.cover_url {
        Some(url) => TidalImage::new(Some(url.clone()), ImageKind::Album)
            .rounded(px(8.))
            .into_any_element(),
        None => div()
            .size_full()
            .rounded_lg()
            .bg(linear_gradient(
                135.,
                linear_color_stop(theme.accent, 0.),
                linear_color_stop(theme.accent.alpha(0.3), 1.),
            ))
            .into_any_element(),
    };
    div()
        .debug_selector(|| "discord-profile-card".into())
        .px(px(15.))
        .py(px(14.))
        .rounded_xl()
        .bg(theme.bg_inset)
        .border_1()
        .border_color(theme.border_subtle)
        .child(
            div()
                .flex()
                .items_start()
                .justify_between()
                .mb_3()
                .text_size(px(13.))
                .line_height(relative(1.35))
                .text_color(theme.text_secondary)
                .child(
                    div().child("Listening to ").child(
                        div()
                            .debug_selector(|| "discord-profile-status".into())
                            .font_weight(TypeRole::LabelLarge.emphasized_weight())
                            .text_color(theme.text_primary)
                            .child(status.to_string()),
                    ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .pl_3()
                        .text_color(theme.text_faint)
                        .child("•••"),
                ),
        )
        .child(
            div()
                .flex()
                .gap_3()
                .child(div().size(px(COVER_SIZE)).flex_shrink_0().child(cover))
                .child(render_track_details(sample, theme)),
        )
        .child(
            div()
                .mt_3()
                .w_full()
                .py_2()
                .rounded_lg()
                .border_1()
                .border_color(theme.border_subtle)
                .text_center()
                .text_size(px(12.))
                .font_weight(TypeRole::TitleMedium.weight())
                .text_color(theme.text_secondary)
                .child("Listen on TIDAL"),
        )
}

fn render_track_details(sample: &Sample, theme: &DerivedTheme) -> Div {
    let credit = match sample.album.is_empty() {
        true => format!("by {}", sample.artist),
        false => format!("by {} on {}", sample.artist, sample.album),
    };
    div()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .truncate()
                .text_size(px(13.5))
                .font_weight(TypeRole::LabelLarge.emphasized_weight())
                .text_color(theme.text_primary)
                .child(sample.title.clone()),
        )
        .child(
            div()
                .truncate()
                .mt(px(2.))
                .text_size(px(12.))
                .text_color(theme.text_secondary)
                .child(credit),
        )
        .child(
            div()
                .truncate()
                .mt(px(2.))
                .text_size(px(11.))
                .text_color(theme.text_muted)
                .child(sample.quality.clone()),
        )
        .child(render_progress(theme))
}

fn render_progress(theme: &DerivedTheme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(9.))
        .mt_2()
        .text_size(px(10.))
        .text_color(theme.text_muted)
        .child("00:19")
        .child(
            div()
                .relative()
                .flex_1()
                .h(px(4.))
                .rounded_sm()
                .bg(white().opacity(0.13))
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .bottom_0()
                        .w(relative(0.05))
                        .rounded_sm()
                        .bg(theme.accent)
                        .child(
                            div()
                                .absolute()
                                .right(px(-3.))
                                .top(relative(0.5))
                                .mt(px(-4.))
                                .size(px(8.))
                                .rounded_full()
                                .bg(theme.accent),
                        ),
                ),
        )
        .child("08:31")
}
