use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;

use super::{Downloads, TrackDownload};
use crate::appearance::{DerivedTheme, TypeRole};

const ICON_SIZE: f32 = 14.;

pub fn render_row_badge(track_id: u64, theme: &DerivedTheme, cx: &App) -> Option<Stateful<Div>> {
    let download = Downloads::global(cx).read(cx).track(track_id)?;
    let (icon, color, tooltip): (_, _, SharedString) = match &download {
        TrackDownload::Queued => (
            "icons/circle-dashed.svg",
            theme.text_disabled,
            "Waiting to download".into(),
        ),
        TrackDownload::Downloading { percent } => (
            "icons/arrow-down-to-line.svg",
            theme.text_muted,
            format!("Downloading: {percent}%").into(),
        ),
        TrackDownload::Ready => (
            "icons/circle-arrow-down.svg",
            theme.accent,
            "Downloaded".into(),
        ),
        TrackDownload::Failed { error } => (
            "icons/circle-alert.svg",
            theme.text_muted,
            format!("Not downloaded yet: {error}").into(),
        ),
        TrackDownload::Unavailable { error } => (
            "icons/cloud-off.svg",
            theme.text_disabled,
            format!("Not available offline: {error}").into(),
        ),
    };
    let percent = match &download {
        TrackDownload::Downloading { percent } => Some(*percent),
        _ => None,
    };
    let state = match &download {
        TrackDownload::Queued => "queued",
        TrackDownload::Downloading { .. } => "downloading",
        TrackDownload::Ready => "ready",
        TrackDownload::Failed { .. } => "failed",
        TrackDownload::Unavailable { .. } => "unavailable",
    };
    let badge = div()
        .id(("download-badge", track_id))
        .debug_selector(|| format!("download-badge-{track_id}-{state}"))
        .flex()
        .items_center()
        .gap_1()
        .flex_shrink_0()
        .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
        .child(svg().path(icon).size(px(ICON_SIZE)).text_color(color))
        .children(percent.map(|percent| {
            div()
                .text_size(px(11.))
                .line_height(px(14.))
                .font_weight(TypeRole::LabelSmall.weight())
                .text_color(theme.text_muted)
                .child(format!("{percent}%"))
        }));
    Some(badge)
}
