use crate::appearance::new_tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::StreamInfo;

use crate::appearance::{DerivedTheme, TypeRole};
use crate::signal_path::SignalPathPanel;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum QualityTier {
    Max,
    HiFi,
    High,
}

impl QualityTier {
    pub(crate) fn label(self) -> &'static str {
        match self {
            QualityTier::Max => "HI-RES LOSSLESS",
            QualityTier::HiFi => "LOSSLESS",
            QualityTier::High => "HIGH",
        }
    }

    pub(crate) fn parse(quality: &str) -> Option<Self> {
        match quality {
            "HI_RES_LOSSLESS" | "HI_RES" => Some(QualityTier::Max),
            "LOSSLESS" => Some(QualityTier::HiFi),
            "HIGH" => Some(QualityTier::High),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct QualityBadge {
    tier: QualityTier,
    pub(super) label: &'static str,
    pub(super) detail: String,
}

pub(crate) fn resolve_quality_badge(
    stream_info: Option<&StreamInfo>,
    track_quality: Option<&str>,
) -> Option<QualityBadge> {
    let quality = stream_info
        .and_then(|info| info.audio_quality.as_deref())
        .filter(|quality| !quality.is_empty())
        .or(track_quality)?;
    let tier = QualityTier::parse(quality).unwrap_or(QualityTier::High);
    let label = tier.label();
    let mut parts = Vec::new();
    if let Some(info) = stream_info {
        if let Some(bit_depth) = info.bit_depth.filter(|depth| *depth > 0) {
            parts.push(format!("{bit_depth}-BIT"));
        }
        if let Some(sample_rate) = info.sample_rate.filter(|rate| *rate > 0) {
            parts.push(format_sample_rate(sample_rate));
        }
        if let Some(codec) = info.codec.as_deref().filter(|codec| !codec.is_empty()) {
            parts.push(codec.to_string());
        }
    }
    Some(QualityBadge {
        tier,
        label,
        detail: parts.join(" "),
    })
}

fn format_sample_rate(sample_rate: u32) -> String {
    if sample_rate < 1000 {
        return format!("{sample_rate}Hz");
    }
    if sample_rate.is_multiple_of(1000) {
        format!("{}kHz", sample_rate / 1000)
    } else {
        format!("{:.1}kHz", sample_rate as f32 / 1000.)
    }
}

pub(crate) fn render_quality_badge(badge: &QualityBadge, theme: &DerivedTheme) -> Stateful<Div> {
    let (background, foreground) = match badge.tier {
        QualityTier::Max => (theme.accent, theme.on_accent),
        QualityTier::HiFi => (theme.accent.alpha(0.7), theme.on_accent),
        QualityTier::High => (theme.bg_button_hover, theme.text_primary),
    };
    div()
        .id("quality-badge")
        .debug_selector(|| "quality-badge".to_string())
        .flex()
        .flex_col()
        .items_end()
        .gap(px(2.))
        .cursor_pointer()
        .hover(|style| style.opacity(0.8))
        .tooltip(|window, cx| new_tooltip("Show signal path").build(window, cx))
        .on_click(|_, _, cx| {
            SignalPathPanel::global(cx).update(cx, |panel, cx| panel.open(cx));
        })
        .when(!badge.detail.is_empty(), |this| {
            this.child(
                div()
                    .text_size(px(9.))
                    .line_height(px(13.5))
                    .font_weight(TypeRole::LabelSmall.weight())
                    .text_color(theme.text_faint)
                    .child(badge.detail.clone()),
            )
        })
        .child(
            div()
                .px_2()
                .py(px(2.))
                .rounded(px(4.))
                .bg(background)
                .text_color(foreground)
                .text_size(px(9.))
                .line_height(px(9.))
                .font_weight(TypeRole::LabelSmall.emphasized_weight())
                .child(badge.label),
        )
}

#[cfg(test)]
mod tests {
    use super::{resolve_quality_badge, QualityBadge, QualityTier};
    use tidal_client::tidal_api::StreamInfo;

    fn make_stream_info(value: serde_json::Value) -> StreamInfo {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn the_badge_names_the_served_quality_and_its_format() {
        let info = make_stream_info(serde_json::json!({
            "url": "",
            "audioQuality": "HI_RES_LOSSLESS",
            "bitDepth": 24,
            "sampleRate": 44100,
            "codec": "FLAC",
        }));
        assert_eq!(
            resolve_quality_badge(Some(&info), Some("LOSSLESS")),
            Some(QualityBadge {
                tier: QualityTier::Max,
                label: "HI-RES LOSSLESS",
                detail: "24-BIT 44.1kHz FLAC".into(),
            })
        );
    }

    #[test]
    fn the_badge_falls_back_to_the_track_quality_before_the_stream_resolves() {
        assert_eq!(
            resolve_quality_badge(None, Some("LOSSLESS")),
            Some(QualityBadge {
                tier: QualityTier::HiFi,
                label: "LOSSLESS",
                detail: String::new(),
            })
        );
        assert_eq!(
            resolve_quality_badge(None, Some("HIGH")).map(|badge| badge.label),
            Some("HIGH")
        );
        assert!(resolve_quality_badge(None, None).is_none());
    }

    #[test]
    fn whole_kilohertz_rates_drop_the_decimal() {
        let info = make_stream_info(serde_json::json!({
            "url": "", "audioQuality": "LOSSLESS", "sampleRate": 48000
        }));
        assert_eq!(
            resolve_quality_badge(Some(&info), None).unwrap().detail,
            "48kHz"
        );
    }
}
