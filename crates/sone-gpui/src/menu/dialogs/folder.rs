use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::frame::{
    render_backdrop, render_error, render_field, render_footer, render_save, render_title,
};
use super::DialogEvent;
use crate::appearance::DerivedTheme;
use crate::collection::{describe_failure, show_failure, Library};
use crate::menu::picker::show_moved_toast;
use crate::navigation::{PlaylistFolder, PlaylistSummary};
use crate::toast::{ToastKind, Toaster};

pub enum FolderDraft {
    New(PlaylistSummary),
    Existing(PlaylistFolder),
}

pub struct FolderDialog {
    draft: FolderDraft,
    name: Entity<InputState>,
    is_saving: bool,
    error: Option<&'static str>,
    _subscription: Subscription,
}

impl EventEmitter<DialogEvent> for FolderDialog {}

impl FolderDialog {
    pub fn new(draft: FolderDraft, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let current_name = match &draft {
            FolderDraft::New(_) => String::new(),
            FolderDraft::Existing(folder) => folder.name.clone(),
        };
        let name = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Folder name")
                .default_value(current_name)
        });
        name.update(cx, |name, cx| {
            name.focus(window, cx);
            name.select_all(window, cx);
        });
        let subscription = cx.subscribe(&name, |this, _, event: &InputEvent, cx| {
            let is_rename = matches!(this.draft, FolderDraft::Existing(_));
            if is_rename && matches!(event, InputEvent::PressEnter { .. }) {
                this.save(cx);
            }
            cx.notify();
        });
        Self {
            draft,
            name,
            is_saving: false,
            error: None,
            _subscription: subscription,
        }
    }

    fn name_text(&self, cx: &App) -> String {
        self.name.read(cx).value().trim().to_string()
    }

    fn can_save(&self, cx: &App) -> bool {
        let name = self.name_text(cx);
        let is_changed = match &self.draft {
            FolderDraft::New(_) => true,
            FolderDraft::Existing(folder) => folder.name != name,
        };
        !name.is_empty() && is_changed && !self.is_saving
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if !self.can_save(cx) {
            return;
        }
        let name = self.name_text(cx);
        self.error = None;
        self.is_saving = true;
        cx.notify();
        let library = Library::global(cx);
        let (edit, failure) = match &self.draft {
            FolderDraft::New(playlist) => {
                let (uuid, name) = (playlist.uuid.clone(), name.clone());
                let edit =
                    library.read(cx).run_edit(
                        move |collection| async move {
                            collection.create_folder(&name, Some(&uuid)).await
                        },
                        cx,
                    );
                (edit, "Failed to create folder")
            }
            FolderDraft::Existing(folder) => {
                let (id, name) = (folder.id.clone(), name.clone());
                let edit = library.read(cx).run_edit(
                    move |collection| async move { collection.rename_folder(&id, &name).await },
                    cx,
                );
                (edit, "Failed to rename folder")
            }
        };
        let moved_title = match &self.draft {
            FolderDraft::New(playlist) => Some(playlist.title.clone()),
            FolderDraft::Existing(_) => None,
        };
        cx.spawn(async move |this, cx| {
            let result = edit.await;
            cx.update(|cx| {
                if result.is_ok() {
                    match &moved_title {
                        Some(title) => show_moved_toast(title, Some(&name), cx),
                        None => {
                            Toaster::show(format!("Renamed to \"{name}\""), ToastKind::Success, cx)
                        }
                    }
                }
                let is_shown = this
                    .update(cx, |this, cx| match result {
                        Ok(()) => cx.emit(DialogEvent::Completed),
                        Err(kind) => {
                            this.is_saving = false;
                            this.error = Some(describe_failure(kind, failure).unwrap_or(failure));
                            cx.notify();
                        }
                    })
                    .is_ok();
                if let (Err(kind), false) = (result, is_shown) {
                    show_failure(kind, failure, cx);
                }
            });
        })
        .detach();
    }
}

impl Render for FolderDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let title = match self.draft {
            FolderDraft::New(_) => "Create folder",
            FolderDraft::Existing(_) => "Rename folder",
        };
        let is_focused = self.name.read(cx).focus_handle(cx).is_focused(window);
        let is_enabled = self.can_save(cx);
        let panel = div()
            .id("folder-dialog")
            .debug_selector(|| "folder-dialog".into())
            .child(render_title(title, &theme, cx))
            .child(
                div()
                    .px_6()
                    .pb_2()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        render_field(is_focused, &theme)
                            .px_4()
                            .py(px(10.))
                            .text_size(px(15.))
                            .child(
                                Input::new(&self.name)
                                    .appearance(false)
                                    .bordered(false)
                                    .focus_bordered(false)
                                    .disabled(self.is_saving),
                            ),
                    )
                    .children(render_error(self.error, &theme)),
            )
            .child(render_footer(
                render_save(is_enabled, self.is_saving, &theme).when(is_enabled, |this| {
                    this.on_click(cx.listener(|this, _, _, cx| this.save(cx)))
                }),
            ));
        render_backdrop(panel, &theme, cx)
    }
}
