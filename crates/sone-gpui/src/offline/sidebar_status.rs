use crate::appearance::new_tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sone_offline::PauseReason;
use sone_store::OfflineState;
use sone_sync::SyncTrigger;

use super::Downloads;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::collection::Library;
use crate::format::format_bytes;
use crate::menu::{DeletionTarget, MenuHost};

pub(super) struct QueueStatus {
    pub(super) icon: &'static str,
    pub(super) text: String,
    pub(super) progress: Option<f32>,
}

pub fn render_sidebar_status(
    is_collapsed: bool,
    is_compact: bool,
    theme: &DerivedTheme,
    cx: &App,
) -> Option<impl IntoElement> {
    let downloads = Downloads::global(cx).read(cx);
    let is_unreachable = Library::global(cx).read(cx).is_unreachable();
    if downloads.is_empty() && !is_unreachable {
        return None;
    }
    let notice = is_unreachable.then(|| {
        if downloads.is_expired() {
            "Offline. Connect once to play your downloads again."
        } else {
            "Offline. Downloaded music is available."
        }
    });
    let queue = (!downloads.is_empty()).then(|| describe_queue(downloads));
    let is_merged = is_compact && !is_collapsed;
    Some(
        div()
            .debug_selector(|| "offline-status".into())
            .px_2()
            .py_2()
            .flex()
            .map(|this| match is_merged {
                true => this.flex_row().items_center(),
                false => this.flex_col(),
            })
            .gap_1()
            .border_t_1()
            .border_color(theme.border_subtle)
            .children(notice.map(|text| {
                let is_icon_only = is_collapsed || (is_merged && queue.is_some());
                render_notice(text, is_icon_only, theme)
                    .when(is_merged && is_icon_only, |this| this.px(px(6.)))
            }))
            .children(queue.map(|queue| {
                render_queue(queue, is_collapsed, theme)
                    .when(is_merged, |this| this.flex_1().min_w_0())
            })),
    )
}

pub(super) fn describe_queue(downloads: &Downloads) -> QueueStatus {
    let ready_count = downloads.count(OfflineState::Ready);
    let downloading_count = downloads.count(OfflineState::Downloading);
    let failed_count = downloads.count(OfflineState::Failed);
    let pending_count = downloading_count + failed_count + downloads.count(OfflineState::Queued);
    let used = format_bytes(downloads.used_bytes());
    let is_key_wrong = downloads.pause_reason() == Some(PauseReason::WrongKey);
    if pending_count == 0 && !is_key_wrong {
        let plural = if ready_count == 1 { "" } else { "s" };
        return QueueStatus {
            icon: "icons/circle-arrow-down.svg",
            text: format!("{ready_count} track{plural} · {used}"),
            progress: None,
        };
    }
    let total_count = ready_count + pending_count;
    let pause = downloads.pause_reason().map(|reason| match reason {
        PauseReason::NoNetwork => "Waiting for a connection",
        PauseReason::LowDiskSpace => "Paused: the disk is almost full",
        PauseReason::RateLimited => "Paused: too many requests",
        PauseReason::ServerErrors => "Paused: TIDAL is not answering",
        PauseReason::SignedOut => "Paused: sign in again",
        PauseReason::WrongKey => "The files belong to another key. Remove them to start over",
    });
    QueueStatus {
        icon: match pause {
            Some(_) => "icons/circle-pause.svg",
            None => "icons/arrow-down-to-line.svg",
        },
        text: match pause {
            Some(pause) => pause.to_string(),
            None if pending_count == failed_count => {
                format!("{ready_count} of {total_count} downloaded, the rest is tried again")
            }
            None => format!("Downloading {ready_count} of {total_count} · {used}"),
        },
        progress: Some(ready_count as f32 / total_count.max(1) as f32),
    }
}

fn render_line(
    icon: &'static str,
    text: SharedString,
    is_collapsed: bool,
    theme: &DerivedTheme,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap_3()
        .px(px(10.))
        .min_w_0()
        .text_color(theme.text_muted)
        .when(is_collapsed, |this| this.justify_center().px_0())
        .child(
            svg()
                .path(icon)
                .size(px(16.))
                .flex_shrink_0()
                .text_color(theme.text_muted),
        )
        .when(!is_collapsed, |this| {
            this.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .font_weight(TypeRole::LabelMedium.weight())
                    .truncate()
                    .child(text),
            )
        })
}

fn render_notice(text: &'static str, is_collapsed: bool, theme: &DerivedTheme) -> Stateful<Div> {
    let hover_bg = theme.border_subtle;
    div()
        .id("offline-notice")
        .debug_selector(|| "offline-notice".into())
        .py_1()
        .rounded_md()
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .tab_index(0)
        .focus_visible(move |style| style.bg(hover_bg))
        .tooltip(move |window, cx| {
            new_tooltip(format!("{text} Click to try again.")).build(window, cx)
        })
        .on_click(|_, _, cx| Library::request_sync(SyncTrigger::NetworkRecovered, cx))
        .child(render_line(
            "icons/wifi-off.svg",
            text.into(),
            is_collapsed,
            theme,
        ))
}

fn render_queue(queue: QueueStatus, is_collapsed: bool, theme: &DerivedTheme) -> Stateful<Div> {
    let text = SharedString::from(queue.text);
    let tooltip = text.clone();
    div()
        .id("download-queue")
        .debug_selector(|| "download-queue".into())
        .flex()
        .flex_col()
        .gap(px(6.))
        .py_1()
        .tooltip(move |window, cx| new_tooltip(tooltip.clone()).build(window, cx))
        .child(
            div()
                .flex()
                .items_center()
                .when(is_collapsed, |this| this.justify_center())
                .child(
                    render_line(queue.icon, text, is_collapsed, theme)
                        .when(!is_collapsed, |this| this.flex_1()),
                )
                .when(!is_collapsed, |this| this.child(render_removal(theme))),
        )
        .children(queue.progress.filter(|_| !is_collapsed).map(|progress| {
            div()
                .mx(px(10.))
                .h(px(2.))
                .rounded_full()
                .bg(theme.hl_med)
                .child(
                    div()
                        .h_full()
                        .w(relative(progress))
                        .rounded_full()
                        .bg(theme.accent),
                )
        }))
}

fn render_removal(theme: &DerivedTheme) -> Stateful<Div> {
    let hover_text = theme.text_primary;
    let focus_bg = theme.hl_med;
    div()
        .id("remove-downloads")
        .debug_selector(|| "remove-downloads".into())
        .group("remove-downloads")
        .p(px(6.))
        .rounded_full()
        .cursor_pointer()
        .tab_index(0)
        .focus_visible(move |style| style.bg(focus_bg))
        .tooltip(|window, cx| new_tooltip("Remove all downloads").build(window, cx))
        .child(
            svg()
                .path("icons/trash.svg")
                .size(px(14.))
                .text_color(theme.text_muted)
                .group_hover("remove-downloads", move |style| {
                    style.text_color(hover_text)
                }),
        )
        .on_click(|_, window, cx| {
            cx.stop_propagation();
            MenuHost::open_confirmation(DeletionTarget::AllDownloads, window, cx);
        })
}
