use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::frame::render_dimmed_backdrop;
use super::DialogEvent;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::collection::{show_failure, Library};
use crate::menu::target::truncate_label;
use crate::toast::{ToastKind, Toaster};

pub enum DeletionTarget {
    Playlist { uuid: String, title: String },
    Folder { id: String, name: String },
}

impl DeletionTarget {
    fn label(&self) -> &str {
        match self {
            Self::Playlist { title, .. } => title,
            Self::Folder { name, .. } => name,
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
        let library = Library::global(cx);
        let (edit, failure) = match &self.target {
            DeletionTarget::Playlist { uuid, .. } => {
                let uuid = uuid.clone();
                let edit = library.read(cx).run_edit(
                    move |collection| async move { collection.delete_playlist(&uuid).await },
                    cx,
                );
                (edit, "Failed to delete playlist")
            }
            DeletionTarget::Folder { id, .. } => {
                let id = id.clone();
                let edit = library.read(cx).run_edit(
                    move |collection| async move { collection.delete_folder(&id).await },
                    cx,
                );
                (edit, "Failed to delete folder")
            }
        };
        let label = truncate_label(self.target.label());
        cx.spawn(async move |this, cx| {
            let result = edit.await;
            cx.update(|cx| match result {
                Ok(()) => Toaster::show(format!("Deleted \"{label}\""), ToastKind::Success, cx),
                Err(kind) => show_failure(kind, failure, cx),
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
        let title = match self.target {
            DeletionTarget::Playlist { .. } => "Delete playlist?",
            DeletionTarget::Folder { .. } => "Delete folder?",
        };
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
                    .child(title),
            )
            .child(
                div()
                    .mb_6()
                    .text_size(px(14.))
                    .font_weight(TypeRole::BodyMedium.weight())
                    .text_color(theme.text_secondary)
                    .child(format!(
                        "Are you sure you want to delete \"{}\"? This can't be undone.",
                        self.target.label()
                    )),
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
                            .child(if is_deleting { "Deleting…" } else { "Delete" })
                            .when(!is_deleting, |this| {
                                this.on_click(cx.listener(|this, _, _, cx| this.delete(cx)))
                            }),
                    ),
            );
        render_dimmed_backdrop(panel, 0.6, cx)
    }
}
