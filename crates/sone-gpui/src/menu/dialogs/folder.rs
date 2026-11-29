use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sone_core::ErrorKind;

use super::frame::{
    render_dialog, render_error, render_field, render_footer, render_save, render_title,
    DIALOG_WIDTH,
};
use super::DialogEvent;
use crate::appearance::DerivedTheme;
use crate::collection::{describe_failure, show_failure, Library};
use crate::menu::picker::show_moved_toast;
use crate::navigation::{PlaylistFolder, PlaylistSummary};
use crate::toast::{ToastKind, Toaster};

#[derive(Clone)]
pub enum FolderDraft {
    New(PlaylistSummary),
    Existing(PlaylistFolder),
}

impl FolderDraft {
    pub fn heading(&self) -> &'static str {
        match self {
            FolderDraft::New(_) => "Create folder",
            FolderDraft::Existing(_) => "Rename folder",
        }
    }

    pub fn initial_name(&self) -> String {
        match self {
            FolderDraft::New(_) => String::new(),
            FolderDraft::Existing(folder) => folder.name.clone(),
        }
    }

    pub fn is_changed(&self, name: &str) -> bool {
        match self {
            FolderDraft::New(_) => true,
            FolderDraft::Existing(folder) => folder.name != name,
        }
    }

    pub fn failure_message(&self) -> &'static str {
        match self {
            FolderDraft::New(_) => "Failed to create folder",
            FolderDraft::Existing(_) => "Failed to rename folder",
        }
    }

    pub fn save(&self, name: String, cx: &mut App) -> Task<Result<(), ErrorKind>> {
        let library = Library::global(cx);
        let (edit, moved_title) = match self {
            FolderDraft::New(playlist) => {
                let (uuid, name) = (playlist.uuid.clone(), name.clone());
                let edit =
                    library.read(cx).run_edit(
                        move |collection| async move {
                            collection.create_folder(&name, Some(&uuid)).await
                        },
                        cx,
                    );
                (edit, Some(playlist.title.clone()))
            }
            FolderDraft::Existing(folder) => {
                let (id, name) = (folder.id.clone(), name.clone());
                let edit = library.read(cx).run_edit(
                    move |collection| async move { collection.rename_folder(&id, &name).await },
                    cx,
                );
                (edit, None)
            }
        };
        cx.spawn(async move |cx| {
            edit.await?;
            cx.update(|cx| match &moved_title {
                Some(title) => show_moved_toast(title, Some(&name), cx),
                None => Toaster::show(format!("Renamed to \"{name}\""), ToastKind::Success, cx),
            });
            Ok(())
        })
    }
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
        let current_name = draft.initial_name();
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
        !name.is_empty() && self.draft.is_changed(&name) && !self.is_saving
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if !self.can_save(cx) {
            return;
        }
        let name = self.name_text(cx);
        self.error = None;
        self.is_saving = true;
        cx.notify();
        let save = self.draft.save(name, cx);
        let failure = self.draft.failure_message();
        cx.spawn(async move |this, cx| {
            let result = save.await;
            cx.update(|cx| {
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
        let title = self.draft.heading();
        let is_focused = self.name.read(cx).focus_handle(cx).is_focused(window);
        let is_enabled = self.can_save(cx);
        render_dialog("folder-dialog", DIALOG_WIDTH, cx)
            .child(render_title(title, cx))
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
            ))
    }
}
