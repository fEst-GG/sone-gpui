use crate::appearance::new_tooltip;
use gpui_kit::*;
use sone_store::OfflineCollection;

use super::{Downloads, TrackDownload};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::collection::show_failure;
use crate::menu::{DeletionTarget, MenuHost};
use crate::pages::controls::ActionButton;
use crate::toast::{ToastKind, Toaster};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ToggleShape {
    HeaderAction,
    Pill,
}

#[derive(IntoElement)]
pub struct DownloadToggle {
    collection: OfflineCollection,
    title: SharedString,
    track_ids: Option<Vec<u64>>,
    shape: ToggleShape,
}

struct ToggleLabel {
    icon: &'static str,
    label: &'static str,
    tooltip: SharedString,
}

impl DownloadToggle {
    pub fn for_header(
        collection: OfflineCollection,
        title: impl Into<SharedString>,
        track_ids: Option<Vec<u64>>,
    ) -> Self {
        Self {
            collection,
            title: title.into(),
            track_ids,
            shape: ToggleShape::HeaderAction,
        }
    }

    pub fn for_pill(
        collection: OfflineCollection,
        title: impl Into<SharedString>,
        track_ids: Option<Vec<u64>>,
    ) -> Self {
        Self {
            shape: ToggleShape::Pill,
            ..Self::for_header(collection, title, track_ids)
        }
    }

    fn describe(&self, is_enabled: bool, downloads: &Downloads) -> ToggleLabel {
        if !is_enabled {
            return ToggleLabel {
                icon: "icons/download.svg",
                label: "Download",
                tooltip: "Download for offline playback".into(),
            };
        }
        let Some(track_ids) = &self.track_ids else {
            return ToggleLabel {
                icon: "icons/arrow-down-to-line.svg",
                label: "Downloading",
                tooltip: "Remove download".into(),
            };
        };
        let settled_count = track_ids
            .iter()
            .filter(|track_id| is_settled(downloads.track(**track_id)))
            .count();
        if settled_count < track_ids.len() || downloads.is_cover_missing(&self.collection) {
            return ToggleLabel {
                icon: "icons/arrow-down-to-line.svg",
                label: "Downloading",
                tooltip: format!("{settled_count} of {} downloaded", track_ids.len()).into(),
            };
        }
        ToggleLabel {
            icon: "icons/circle-arrow-down.svg",
            label: "Downloaded",
            tooltip: "Remove download".into(),
        }
    }
}

fn is_settled(download: Option<TrackDownload>) -> bool {
    matches!(
        download,
        Some(TrackDownload::Ready | TrackDownload::Unavailable { .. })
    )
}

fn toggle(
    collection: OfflineCollection,
    title: SharedString,
    is_enabled: bool,
    window: &mut Window,
    cx: &mut App,
) {
    if is_enabled {
        let target = DeletionTarget::Download { collection, title };
        MenuHost::open_confirmation(target, window, cx);
        return;
    }
    let edit = Downloads::global(cx).update(cx, |downloads, cx| {
        downloads.set_enabled(collection, true, cx)
    });
    cx.spawn(async move |cx| {
        let result = edit.await;
        cx.update(|cx| match result {
            Ok(()) => Toaster::show(format!("Downloading \"{title}\""), ToastKind::Success, cx),
            Err(kind) => show_failure(kind, "Failed to start the download", cx),
        });
    })
    .detach();
}

impl RenderOnce for DownloadToggle {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let downloads = Downloads::global(cx);
        let is_enabled = downloads.read(cx).is_enabled(&self.collection);
        let label = self.describe(is_enabled, downloads.read(cx));
        let button = match self.shape {
            ToggleShape::HeaderAction => ActionButton::new(label.icon, label.label)
                .tooltip(label.tooltip)
                .with_active(is_enabled)
                .selector(format!("playlist-{}", label.label))
                .build(&theme),
            ToggleShape::Pill => render_pill(label, is_enabled, &theme),
        };
        let Self {
            collection, title, ..
        } = self;
        let focus_bg = theme.hl_med;
        button
            .tab_index(0)
            .focus_visible(move |style| style.bg(focus_bg).rounded_md())
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                toggle(collection.clone(), title.clone(), is_enabled, window, cx);
            })
    }
}

fn render_pill(label: ToggleLabel, is_enabled: bool, theme: &DerivedTheme) -> Stateful<Div> {
    let color = if is_enabled {
        theme.accent
    } else {
        theme.text_primary
    };
    let button_hover = theme.bg_button.alpha(0.6);
    let tooltip = label.tooltip;
    div()
        .id("download-toggle")
        .debug_selector(|| format!("download-toggle-{}", label.label))
        .flex()
        .items_center()
        .gap_2()
        .px_6()
        .py(px(10.))
        .rounded_full()
        .cursor_pointer()
        .text_size(px(14.))
        .font_weight(TypeRole::LabelLarge.emphasized_weight())
        .text_color(color)
        .bg(theme.bg_button.alpha(0.4))
        .hover(move |style| style.bg(button_hover))
        .tooltip(move |window, cx| new_tooltip(tooltip.clone()).build(window, cx))
        .child(svg().path(label.icon).size(px(18.)).text_color(color))
        .child(label.label)
}
