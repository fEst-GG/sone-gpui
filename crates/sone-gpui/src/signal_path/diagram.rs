use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sone_audio::signal_path::SignalPath;

use super::diagram_parts::{render_cable, render_chip, render_legend, render_node};
use super::flow::{SignalSummary, Verdict};
use super::format::dac_display_name;
use super::view::{verdict_colors, SignalPathView, AMBER, AMBER_TEXT, GREEN, MONO, RED};
use crate::appearance::{render_tracked_line, DerivedTheme, TypeRole};
use crate::playback::PREVIEW_NOTE;

pub fn verdict_line(summary: &SignalSummary) -> String {
    let flow = &summary.flow;
    let plural = |count: usize| if count == 1 { "" } else { "S" };
    if flow.is_pristine {
        return match flow.is_promotion_lossless {
            true => "PRISTINE \u{b7} BIT-TRANSPARENT \u{2014} LOSSLESS PROMOTION",
            false => "PRISTINE \u{2014} NO ALTERATIONS DETECTED",
        }
        .to_string();
    }
    match (flow.lossy_count, flow.altered_count) {
        (0, 0) => "MODIFIED".to_string(),
        (0, altered) => format!("MODIFIED \u{2014} {altered} STAGE{}", plural(altered)),
        (lossy, 0) => format!("NOT PRISTINE \u{2014} {lossy} LOSSY STAGE{}", plural(lossy)),
        (lossy, altered) => format!(
            "NOT PRISTINE \u{2014} {lossy} LOSSY STAGE{} \u{b7} {altered} MODIFIED",
            plural(lossy)
        ),
    }
}

pub fn render_diagram(
    path: Option<&SignalPath>,
    summary: &SignalSummary,
    is_preview: bool,
    theme: &DerivedTheme,
    cx: &mut Context<SignalPathView>,
) -> impl IntoElement {
    let (word, _, word_color) = verdict_colors(summary.verdict);
    let dot = match summary.verdict {
        Verdict::Pristine => rgb(GREEN),
        Verdict::Lossy => rgb(RED),
        Verdict::Modified => rgb(AMBER),
    };
    let flow = &summary.flow;
    let dac = dac_display_name(path);
    div()
        .debug_selector(|| "signal-path-diagram".to_string())
        .child(
            div()
                .pl_6()
                .pr(px(96.))
                .pt_5()
                .pb_3()
                .flex()
                .items_center()
                .gap_3()
                .border_b_1()
                .border_color(theme.border_subtle)
                .child(div().size(px(10.)).flex_shrink_0().rounded_full().bg(dot))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            render_tracked_line(word, 14., 0.15)
                                .font_family(MONO)
                                .font_weight(FontWeight::BOLD)
                                .text_color(word_color),
                        )
                        .child(
                            div()
                                .mt(px(2.))
                                .truncate()
                                .text_size(px(11.))
                                .text_color(theme.text_muted)
                                .child(summary.headline.clone()),
                        )
                        .when(is_preview, |this| {
                            this.child(
                                div()
                                    .debug_selector(|| "signal-path-preview-note".to_string())
                                    .mt(px(2.))
                                    .text_size(px(11.))
                                    .font_weight(TypeRole::LabelMedium.weight())
                                    .text_color(theme.error)
                                    .child(PREVIEW_NOTE),
                            )
                        }),
                ),
        )
        .child(render_track_header(summary, path, dac, theme))
        .child(
            div()
                .px_6()
                .pt_2()
                .pb_5()
                .child(
                    div()
                        .flex()
                        .items_stretch()
                        .children(flow.nodes.iter().enumerate().map(|(index, node)| {
                            div()
                                .flex()
                                .items_stretch()
                                .flex_1()
                                .child(render_node(node, theme))
                                .when(index < flow.nodes.len() - 1, |this| {
                                    this.child(render_cable(&flow.cables[index], theme))
                                })
                        })),
                )
                .child(render_legend(theme)),
        )
        .when(!flow.alterations.is_empty(), |this| {
            this.child(
                div()
                    .px_6()
                    .pb_4()
                    .pt_4()
                    .border_t_1()
                    .border_color(theme.border_subtle)
                    .flex()
                    .flex_col()
                    .gap_2()
                    .children(flow.alterations.iter().map(|alteration| {
                        let color = match alteration.is_lossy {
                            true => rgb(RED),
                            false => rgb(AMBER_TEXT),
                        };
                        div()
                            .flex()
                            .items_start()
                            .gap_3()
                            .text_size(px(11.))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(color)
                                    .child("\u{2573}"),
                            )
                            .child(
                                div()
                                    .w(px(120.))
                                    .flex_shrink_0()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(color)
                                    .child(alteration.label),
                            )
                            .child(
                                div()
                                    .w(px(170.))
                                    .flex_shrink_0()
                                    .font_family(MONO)
                                    .text_color(theme.text_primary)
                                    .child(alteration.detail.clone()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .text_color(theme.text_muted)
                                    .child(alteration.reason.clone()),
                            )
                    })),
            )
        })
        .child(
            div()
                .relative()
                .px_4()
                .py_3()
                .border_t_1()
                .border_color(theme.border_subtle)
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(11.))
                .font_weight(FontWeight::BOLD)
                .text_color(match (flow.is_pristine, flow.lossy_count) {
                    (true, _) => rgb(GREEN),
                    (false, 0) => rgb(AMBER_TEXT),
                    _ => rgb(RED),
                })
                .child(
                    div()
                        .id("signal-path-back")
                        .debug_selector(|| "signal-path-back".to_string())
                        .absolute()
                        .left(px(12.))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .px(px(10.))
                        .py(px(4.))
                        .rounded_full()
                        .border_1()
                        .border_color(theme.border_subtle)
                        .bg(theme.bg_surface.alpha(0.6))
                        .text_size(px(10.))
                        .text_color(theme.text_muted)
                        .cursor_pointer()
                        .hover({
                            let (hover_bg, hover_text) =
                                (theme.bg_button_hover, theme.text_primary);
                            move |style| style.bg(hover_bg).text_color(hover_text)
                        })
                        .on_click(cx.listener(|this, _, _, cx| this.collapse(cx)))
                        .child(
                            svg()
                                .path("icons/arrow-left.svg")
                                .size(px(11.))
                                .text_color(theme.text_muted),
                        )
                        .child("BACK"),
                )
                .child(
                    div()
                        .debug_selector(|| "signal-path-verdict-line".to_string())
                        .child(verdict_line(summary)),
                ),
        )
}

fn render_track_header(
    summary: &SignalSummary,
    path: Option<&SignalPath>,
    dac: Option<String>,
    theme: &DerivedTheme,
) -> impl IntoElement {
    let flow = &summary.flow;
    div()
        .px_6()
        .pt_5()
        .pb_3()
        .child(
            div()
                .pr_10()
                .flex()
                .text_size(px(13.))
                .text_color(theme.text_primary)
                .map(|this| match &flow.track_title {
                    Some(title) => this
                        .child(
                            div()
                                .debug_selector(|| "signal-path-track".to_string())
                                .min_w_0()
                                .truncate()
                                .child(title.clone()),
                        )
                        .when_some(flow.track_artist.clone(), |this, artist| {
                            this.child(
                                div()
                                    .debug_selector(|| "signal-path-artist".to_string())
                                    .min_w_0()
                                    .truncate()
                                    .text_color(theme.text_muted)
                                    .child(format!(" \u{2014} {artist}")),
                            )
                        }),
                    None => this.child(div().text_color(theme.text_muted).child("No track")),
                }),
        )
        .child(
            div()
                .mt_1()
                .flex()
                .items_center()
                .gap_2()
                .font_family(MONO)
                .text_size(px(10.))
                .text_color(theme.text_faint)
                .when(!flow.source_quality_line.is_empty(), |this| {
                    this.child(flow.source_quality_line.clone())
                })
                .when_some(flow.source_quality.clone(), |this, quality| {
                    this.child("\u{b7}").child(quality)
                })
                .when_some(dac, |this, dac| {
                    this.child("\u{b7}")
                        .child(div().max_w(px(260.)).truncate().child(dac))
                })
                .child(
                    div()
                        .ml_auto()
                        .pr_2()
                        .flex()
                        .gap(px(6.))
                        .when(path.is_some_and(|path| path.exclusive_mode), |this| {
                            this.child(render_chip("EXCLUSIVE", theme.text_muted, theme))
                        })
                        .when(path.is_some_and(|path| path.bit_perfect), |this| {
                            this.child(render_chip("BIT-PERFECT", rgb(GREEN), theme))
                        }),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::verdict_line;
    use crate::signal_path::flow::signal_summary;

    fn line(over: &str) -> String {
        let path = serde_json::from_value(base(serde_json::from_str(over).unwrap())).unwrap();
        verdict_line(&signal_summary(Some(&path), None, None))
    }

    fn base(over: serde_json::Value) -> serde_json::Value {
        let mut path: serde_json::Value = serde_json::from_str(
            r#"{"backend":"DirectAlsa","decodedFormat":"S24_32LE","decodedRate":96000,
            "decodedChannels":2,"outputFormat":"S24_32LE","outputRate":96000,
            "outputChannels":2,"outputDevice":null,"exclusiveMode":true,
            "bitPerfect":true,"volumeNormalization":false,"userVolume":1.0,
            "normGainFactor":1.0,"resampledFrom":null,"resampledTo":null,
            "promotedFrom":null,"promotedTo":null,"formatFallbackFrom":null,
            "formatFallbackTo":null,"dac":null,"osMixer":null}"#,
        )
        .unwrap();
        for (key, value) in over.as_object().unwrap() {
            path[key] = value.clone();
        }
        path
    }

    #[test]
    fn the_verdict_line_counts_lossy_and_modified_stages() {
        assert_eq!(line("{}"), "PRISTINE \u{2014} NO ALTERATIONS DETECTED");
        let resampled = line(r#"{"resampledFrom":192000,"resampledTo":96000}"#);
        assert_eq!(resampled, "NOT PRISTINE \u{2014} 1 LOSSY STAGE");
        assert_eq!(line(r#"{"userVolume":0.5}"#), "MODIFIED \u{2014} 1 STAGE");
        let mixed = line(
            r#"{"formatFallbackFrom":"S32_LE","formatFallbackTo":"S16_LE",
            "userVolume":0.5,"volumeNormalization":true,"normGainFactor":0.5}"#,
        );
        assert_eq!(
            mixed,
            "NOT PRISTINE \u{2014} 1 LOSSY STAGE \u{b7} 2 MODIFIED"
        );
    }
}
