use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sone_core::ErrorKind;
use sone_store::OfflineCollection;

use super::frame::render_dimmed_backdrop;
use super::DialogEvent;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::collection::{show_failure, Library};
use crate::menu::target::truncate_label;
use crate::offline::Downloads;
use crate::toast::{ToastKind, Toaster};

pub enum DeletionTarget {
    Playlist {
        uuid: String,
        title: String,
    },
    Folder {
        id: String,
        name: String,
    },
    Download {
        collection: OfflineCollection,
        title: SharedString,
    },
    AllDownloads,
}

impl DeletionTarget {
    fn question(&self) -> &'static str {
        match self {
            Self::Playlist { .. } => "Delete playlist?",
            Self::Folder { .. } => "Delete folder?",
            Self::Download { .. } => "Remove download?",
            Self::AllDownloads => "Remove all downloads?",
        }
    }

    fn consequence(&self) -> String {
        match self {
            Self::Playlist { title: label, .. } | Self::Folder { name: label, .. } => {
                format!("Are you sure you want to delete \"{label}\"? This can't be undone.")
            }
            Self::Download { title, .. } => format!(
                "The files of \"{title}\" are deleted from this device, and new tracks in it \
                 are no longer downloaded."
            ),
            Self::AllDownloads => "Every downloaded file is deleted from this device, and \
                downloading is turned off everywhere."
                .into(),
        }
    }

    fn button_labels(&self) -> (&'static str, &'static str) {
        match self {
            Self::Playlist { .. } | Self::Folder { .. } => ("Delete", "Deleting…"),
            Self::Download { .. } | Self::AllDownloads => ("Remove", "Removing…"),
        }
    }

    fn success_message(&self) -> String {
        match self {
            Self::Playlist { title: label, .. } | Self::Folder { name: label, .. } => {
                format!("Deleted \"{}\"", truncate_label(label))
            }
            Self::Download { title, .. } => {
                format!("Removed the download of \"{}\"", truncate_label(title))
            }
            Self::AllDownloads => "Removed all downloads".into(),
        }
    }

    fn failure_message(&self) -> &'static str {
        match self {
            Self::Playlist { .. } => "Failed to delete playlist",
            Self::Folder { .. } => "Failed to delete folder",
            Self::Download { .. } | Self::AllDownloads => "Failed to remove the downloads",
        }
    }

    fn delete(&self, cx: &mut App) -> Task<Result<(), ErrorKind>> {
        let library = Library::global(cx);
        let downloads = Downloads::global(cx);
        match self {
            Self::Playlist { uuid, .. } => {
                let uuid = uuid.clone();
                library.read(cx).run_edit(
                    move |collection| async move { collection.delete_playlist(&uuid).await },
                    cx,
                )
            }
            Self::Folder { id, .. } => {
                let id = id.clone();
                library.read(cx).run_edit(
                    move |collection| async move { collection.delete_folder(&id).await },
                    cx,
                )
            }
            Self::Download { collection, .. } => {
                let collection = collection.clone();
                downloads.update(cx, |downloads, cx| {
                    downloads.set_enabled(collection, false, cx)
                })
            }
            Self::AllDownloads => downloads.update(cx, |downloads, cx| downloads.remove_all(cx)),
        }
    }
}

pub struct ConfirmDialog {
    target: DeletionTarget,
    is_deleting: bool,
    focus_handle: FocusHandle,
}

impl EventEmitter<DialogEvent> for ConfirmDialog {}

impl ConfirmDialog {
    pub fn new(target: DeletionTarget, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        Self {
            target,
            is_deleting: false,
            focus_handle,
        }
    }

    fn delete(&mut self, cx: &mut Context<Self>) {
        self.is_deleting = true;
        cx.notify();
        let edit = self.target.delete(cx);
        let success_message = self.target.success_message();
        let failure_message = self.target.failure_message();
        cx.spawn(async move |this, cx| {
            let result = edit.await;
            cx.update(|cx| match result {
                Ok(()) => Toaster::show(success_message, ToastKind::Success, cx),
                Err(kind) => show_failure(kind, failure_message, cx),
            });
            this.update(cx, |_, cx| cx.emit(DialogEvent::Completed))
                .ok();
        })
        .detach();
    }
}

impl Render for ConfirmDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let (label, busy_label) = self.target.button_labels();
        let (hover_text, hover_bg) = (theme.text_primary, theme.hl_med);
        let is_deleting = self.is_deleting;
        let render_button = |id: &'static str| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .px_4()
                .py_2()
                .rounded_lg()
                .cursor_pointer()
                .text_size(px(14.))
                .font_weight(TypeRole::LabelLarge.weight())
        };
        let panel = div()
            .id("confirm-dialog")
            .debug_selector(|| "confirm-dialog".into())
            .track_focus(&self.focus_handle)
            .max_w(px(400.))
            .w_full()
            .mx_4()
            .p_6()
            .bg(theme.bg_elevated)
            .rounded_xl()
            .shadow_2xl()
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .mb_2()
                    .text_size(px(18.))
                    .font_weight(TypeRole::TitleLarge.emphasized_weight())
                    .text_color(theme.text_primary)
                    .child(self.target.question()),
            )
            .child(
                div()
                    .mb_6()
                    .text_size(px(14.))
                    .font_weight(TypeRole::BodyMedium.weight())
                    .text_color(theme.text_secondary)
                    .child(self.target.consequence()),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_3()
                    .child(
                        render_button("confirm-cancel")
                            .text_color(theme.text_secondary)
                            .hover(move |style| style.text_color(hover_text).bg(hover_bg))
                            .child("Cancel")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::Dismissed))),
                    )
                    .child(
                        render_button("confirm-delete")
                            .bg(theme.error)
                            .text_color(white())
                            .hover(|style| style.opacity(0.9))
                            .when(is_deleting, |this| this.opacity(0.5))
                            .child(if is_deleting { busy_label } else { label })
                            .when(!is_deleting, |this| {
                                this.on_click(cx.listener(|this, _, _, cx| this.delete(cx)))
                            }),
                    ),
            );
        render_dimmed_backdrop(panel, 0.6, cx)
    }
}
