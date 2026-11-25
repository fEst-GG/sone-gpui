use gpui_kit::base::slider::SliderState;
use gpui_kit::base::{Slider, SliderIndicator, SliderTrack};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{TransportControls, TransportStyle};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::format::format_time;

const ROW_HEIGHT: f32 = 17.;

pub(super) struct ScrubberState {
    pub position: f32,
    pub duration: f32,
    pub has_track: bool,
    pub is_dragging: bool,
    pub is_time_left_shown: bool,
}

pub(super) fn render_scrubber(
    style: &TransportStyle,
    slider: &Entity<SliderState>,
    state: ScrubberState,
    theme: &DerivedTheme,
    cx: &mut Context<TransportControls>,
) -> impl IntoElement {
    let ScrubberState {
        position,
        duration,
        has_track,
        is_dragging,
        is_time_left_shown,
    } = state;
    let progress = if duration > 0. {
        (position / duration).clamp(0., 1.)
    } else {
        0.
    };
    let total_label = if !has_track {
        "0:00".to_string()
    } else if is_time_left_shown {
        format!("-{}", format_time((duration - position).max(0.)))
    } else {
        format_time(duration)
    };
    let accent = theme.accent;
    let fill = relative(progress);
    let idle_top = style.idle_fill_top;
    let knob_size = style.knob_size;
    let can_toggle = style.can_toggle_time_left;
    div()
        .w_full()
        .flex()
        .items_center()
        .gap_2()
        .text_color(theme.text_muted)
        .text_size(px(style.time_size))
        .font_weight(TypeRole::LabelSmall.weight())
        .child(
            div()
                .min_w(px(40.))
                .text_right()
                .child(format_time(position)),
        )
        .child(
            div().group("scrubber").flex_1().child(
                Slider::new(slider).w_full().cursor_pointer().child(
                    SliderTrack::new(slider)
                        .relative()
                        .w_full()
                        .h(px(ROW_HEIGHT))
                        .flex()
                        .items_center()
                        .child(
                            SliderIndicator::new(slider)
                                .debug_selector(|| "seek-bar".into())
                                .relative()
                                .w_full()
                                .h(px(style.track_height))
                                .rounded_full()
                                .bg(theme.slider_track)
                                .child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .w(fill)
                                        .rounded_full()
                                        .map(|this| {
                                            if is_dragging {
                                                this.top_0().h_full().bg(accent)
                                            } else {
                                                this.top(px(idle_top))
                                                    .h(px(3.))
                                                    .bg(theme.slider_fill)
                                            }
                                        })
                                        .group_hover("scrubber", move |style| {
                                            style.top_0().h_full().bg(accent)
                                        }),
                                )
                                .when(!is_dragging, |this| {
                                    this.child(render_track_edges(style, theme))
                                }),
                        )
                        .child(
                            div()
                                .absolute()
                                .top(px((ROW_HEIGHT - knob_size) / 2.))
                                .left(fill)
                                .ml(px(-knob_size / 2.))
                                .size(px(knob_size))
                                .rounded_full()
                                .bg(theme.text_primary)
                                .shadow_md()
                                .opacity(if is_dragging { 1. } else { 0. })
                                .group_hover("scrubber", |style| style.opacity(1.)),
                        ),
                ),
            ),
        )
        .child(
            div()
                .id("total-time")
                .min_w(px(40.))
                .when(can_toggle, |this| this.cursor_pointer())
                .child(total_label)
                .when(can_toggle, |this| {
                    this.on_click(cx.listener(move |this, _, _, cx| {
                        if has_track {
                            this.toggle_time_left(cx);
                        }
                    }))
                }),
        )
}

fn render_track_edges(style: &TransportStyle, theme: &DerivedTheme) -> Div {
    let color = if style.has_slider_border_edges {
        theme.slider_border
    } else {
        theme.bg_elevated
    };
    let render_edge = || div().absolute().left_0().right_0().h(px(1.)).bg(color);
    div()
        .absolute()
        .inset_0()
        .group_hover("scrubber", |style| style.invisible())
        .child(render_edge().top_0())
        .child(render_edge().bottom_0())
}
