use gpui_kit::base::slider::SliderState;
use gpui_kit::base::{Slider, SliderIndicator, SliderTrack};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::VideoStatus;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::format::format_time;

const ROW_HEIGHT: f32 = 17.;
const TRACK_HEIGHT: f32 = 4.;
const KNOB_SIZE: f32 = 12.;
const TIME_WIDTH: f32 = 40.;
const PLAY_SIZE: f32 = 36.;
const PLAY_ICON_SIZE: f32 = 16.;

pub(super) fn render_seek_bar(
    slider: &Entity<SliderState>,
    position_secs: f32,
    duration_secs: f32,
    theme: &DerivedTheme,
) -> Div {
    let progress = match duration_secs > 0. {
        true => (position_secs / duration_secs).clamp(0., 1.),
        false => 0.,
    };
    let fill = relative(progress);
    div()
        .w_full()
        .flex()
        .items_center()
        .gap_2()
        .text_size(px(12.))
        .font_weight(TypeRole::LabelSmall.weight())
        .text_color(theme.text_muted)
        .child(
            div()
                .min_w(px(TIME_WIDTH))
                .text_right()
                .child(format_time(position_secs)),
        )
        .child(
            div().group("video-seek").flex_1().child(
                Slider::new(slider).w_full().cursor_pointer().child(
                    SliderTrack::new(slider)
                        .relative()
                        .w_full()
                        .h(px(ROW_HEIGHT))
                        .flex()
                        .items_center()
                        .child(
                            SliderIndicator::new(slider)
                                .debug_selector(|| "video-seek-bar".into())
                                .relative()
                                .w_full()
                                .h(px(TRACK_HEIGHT))
                                .rounded_full()
                                .bg(theme.slider_track)
                                .child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .top_0()
                                        .h_full()
                                        .w(fill)
                                        .rounded_full()
                                        .bg(theme.accent),
                                ),
                        )
                        .child(
                            div()
                                .absolute()
                                .top(px((ROW_HEIGHT - KNOB_SIZE) / 2.))
                                .left(fill)
                                .ml(px(-KNOB_SIZE / 2.))
                                .size(px(KNOB_SIZE))
                                .rounded_full()
                                .bg(theme.text_primary)
                                .shadow_md()
                                .opacity(0.)
                                .group_hover("video-seek", |style| style.opacity(1.)),
                        ),
                ),
            ),
        )
        .child(
            div()
                .min_w(px(TIME_WIDTH))
                .child(format_time(duration_secs)),
        )
}

pub(super) fn render_play_button(status: VideoStatus, theme: &DerivedTheme) -> Stateful<Div> {
    let (icon, is_enabled) = match status {
        VideoStatus::Playing => ("icons/pause-filled.svg", true),
        VideoStatus::Paused | VideoStatus::Ended => ("icons/play-filled.svg", true),
        VideoStatus::Loading | VideoStatus::Failed => ("icons/play-filled.svg", false),
    };
    div()
        .id("video-play-pause")
        .debug_selector(|| "video-play-pause".into())
        .flex_shrink_0()
        .size(px(PLAY_SIZE))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(theme.text_primary)
        .opacity(if is_enabled { 1. } else { 0.4 })
        .when(is_enabled, |this| this.cursor_pointer())
        .child(
            svg()
                .path(icon)
                .size(px(PLAY_ICON_SIZE))
                .text_color(theme.bg_base),
        )
}

pub(super) fn render_status(status: VideoStatus, message: Option<&SharedString>) -> Option<Div> {
    let label: SharedString = match status {
        VideoStatus::Loading => "Loading video…".into(),
        VideoStatus::Failed => message.cloned().unwrap_or_else(|| "".into()),
        VideoStatus::Playing | VideoStatus::Paused | VideoStatus::Ended => return None,
    };
    Some(
        div()
            .debug_selector(|| "video-status".into())
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .px_6()
            .text_center()
            .text_size(px(14.))
            .text_color(white().opacity(0.8))
            .child(label),
    )
}
