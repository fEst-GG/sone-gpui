use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::flow::SignalSummary;
use super::format::{dac_display_name, signal_source_summary};
use super::view::{verdict_colors, SignalPathView, MONO};
use crate::appearance::{render_tracked_line, DerivedTheme, TypeRole};
use crate::playback::{is_subscription_preview, PREVIEW_NOTE};

impl SignalPathView {
    pub(super) fn render_compact(
        &self,
        path: Option<&sone_audio::signal_path::SignalPath>,
        stream_info: Option<&tidal_client::tidal_api::StreamInfo>,
        summary: &SignalSummary,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let (word, ring, _) = verdict_colors(summary.verdict);
        let source = signal_source_summary(stream_info);
        let dac = dac_display_name(path);
        let quality = stream_info.and_then(|info| info.audio_quality.clone());
        let flags = compact_flags(path);
        div()
            .debug_selector(|| "signal-path-compact".to_string())
            .px_8()
            .pt_12()
            .pb(px(28.))
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .child(
                div()
                    .relative()
                    .size(px(176.))
                    .mb(px(28.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded_full()
                            .border(px(3.))
                            .border_color(ring.alpha(0.55)),
                    )
                    .child(
                        div()
                            .absolute()
                            .inset(px(8.))
                            .rounded_full()
                            .border_1()
                            .border_color(ring.alpha(0.18)),
                    )
                    .child(
                        render_tracked_line(word, 19., 0.18)
                            .font_family(MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_color(ring),
                    ),
            )
            .child(
                div()
                    .debug_selector(|| "signal-path-headline".to_string())
                    .max_w(px(360.))
                    .mb_4()
                    .text_size(px(13.))
                    .line_height(px(21.125))
                    .text_color(theme.text_primary)
                    .child(summary.headline.clone()),
            )
            .when(is_subscription_preview(stream_info), |this| {
                this.child(
                    div()
                        .debug_selector(|| "signal-path-preview-note".to_string())
                        .mb_4()
                        .text_size(px(11.))
                        .font_weight(TypeRole::LabelMedium.weight())
                        .text_color(theme.error)
                        .child(PREVIEW_NOTE),
                )
            })
            .when(!source.is_empty() || dac.is_some(), |this| {
                this.child(
                    div()
                        .max_w(px(360.))
                        .mb_4()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(2.))
                        .text_size(px(11.))
                        .text_color(theme.text_muted)
                        .when(!source.is_empty(), |this| {
                            this.child(
                                div()
                                    .flex()
                                    .font_family(MONO)
                                    .child(source.clone())
                                    .when_some(quality.clone(), |this, quality| {
                                        this.child(
                                            div()
                                                .text_color(theme.text_faint.alpha(0.4))
                                                .child(" \u{b7} "),
                                        )
                                        .child(div().text_color(theme.text_faint).child(quality))
                                    }),
                            )
                        })
                        .when_some(dac.clone(), |this, dac| {
                            this.child(div().max_w(px(360.)).truncate().child(dac))
                        }),
                )
            })
            .when(!flags.is_empty(), |this| {
                this.child(
                    div()
                        .debug_selector(|| "signal-path-flags".to_string())
                        .mb(px(24.))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_center()
                        .gap_x_3()
                        .gap_y_1()
                        .font_family(MONO)
                        .text_size(px(10.5))
                        .text_color(theme.text_faint)
                        .children(flags.iter().enumerate().flat_map(|(index, flag)| {
                            [
                                (index > 0).then(|| {
                                    div()
                                        .text_color(theme.text_faint.alpha(0.4))
                                        .child("\u{b7}")
                                }),
                                Some(div().child(flag.to_uppercase())),
                            ]
                            .into_iter()
                            .flatten()
                        })),
                )
            })
            .child(
                div()
                    .id("signal-path-expand")
                    .debug_selector(|| "signal-path-expand".to_string())
                    .group("signal-path-expand")
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_4()
                    .py_2()
                    .rounded_full()
                    .border_1()
                    .border_color(theme.border_subtle)
                    .bg(theme.bg_surface.alpha(0.6))
                    .text_color(theme.text_muted)
                    .text_size(px(11.))
                    .font_weight(TypeRole::LabelMedium.weight())
                    .cursor_pointer()
                    .hover({
                        let (hover_bg, hover_text) = (theme.bg_button_hover, theme.text_primary);
                        move |style| style.bg(hover_bg).text_color(hover_text)
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.panel
                            .update(cx, |panel, cx| panel.set_expanded(true, cx));
                    }))
                    .child(render_tracked_line("SEE THE FULL PATH", 11., 0.1))
                    .child(
                        svg()
                            .path("icons/arrow-right.svg")
                            .size(px(12.))
                            .text_color(theme.text_muted),
                    ),
            )
    }
}

fn compact_flags(path: Option<&sone_audio::signal_path::SignalPath>) -> Vec<String> {
    let Some(path) = path else {
        return Vec::new();
    };
    let is_direct = path.backend.as_deref() == Some(super::verdict::DIRECT_ALSA);
    let mut flags = Vec::new();
    if path.exclusive_mode {
        flags.push("exclusive".to_string());
    }
    if path.bit_perfect {
        flags.push("bit-perfect".to_string());
    }
    if let Some(mixer) = path.os_mixer.as_ref().filter(|_| !is_direct) {
        flags.push(mixer.server.clone());
    }
    if let Some(backend) = path.backend.clone().filter(|backend| !backend.is_empty()) {
        flags.push(backend);
    }
    flags
}
