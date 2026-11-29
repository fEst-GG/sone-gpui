use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::button::{render_button, ButtonStyle};
use super::card_row::EDGE_PADDING_PX;
use super::focus::{FocusRing, TextEdit};
use super::keyboard::{apply_edit, render_keyboard};
use super::page::render_page_title;
use crate::appearance::DerivedTheme;
use crate::collection::describe_failure;
use crate::menu::{DeletionTarget, DialogRequest, FolderDraft, PlaylistDraft};

const CANCEL_LABEL: &str = "Cancel";
const SAVE_LABEL: &str = "Save";

#[derive(Default)]
pub struct PromptClosed {
    pub deleted_playlist: Option<String>,
}

enum PromptKind {
    Playlist(PlaylistDraft),
    Folder(FolderDraft),
    Confirmation(DeletionTarget),
}

pub struct TvPrompt {
    kind: PromptKind,
    ring: FocusRing,
    scroll: ScrollHandle,
    text: String,
    is_busy: bool,
    error: Option<&'static str>,
}

impl EventEmitter<PromptClosed> for TvPrompt {}

impl TvPrompt {
    pub fn new(request: &DialogRequest, ring: FocusRing) -> Self {
        let (kind, text) = match request {
            DialogRequest::Playlist(draft) => {
                (PromptKind::Playlist(draft.clone()), draft.initial_title())
            }
            DialogRequest::Folder(draft) => {
                (PromptKind::Folder(draft.clone()), draft.initial_name())
            }
            DialogRequest::Confirmation(target) => {
                (PromptKind::Confirmation(target.clone()), String::new())
            }
        };
        Self {
            kind,
            ring,
            scroll: ScrollHandle::new(),
            text,
            is_busy: false,
            error: None,
        }
    }

    #[cfg(test)]
    pub(super) fn text(&self) -> &str {
        &self.text
    }

    pub(super) fn is_busy(&self) -> bool {
        self.is_busy
    }

    fn edit(&mut self, edit: TextEdit, cx: &mut Context<Self>) -> bool {
        let is_deletion = edit == TextEdit::DeleteBack;
        let is_changed = apply_edit(&mut self.text, edit);
        cx.notify();
        is_changed || is_deletion
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        let title = self.text.trim().to_string();
        let (save_task, failure) = match &self.kind {
            _ if self.is_busy => return,
            PromptKind::Playlist(_) | PromptKind::Folder(_) if title.is_empty() => return,
            PromptKind::Folder(draft) if !draft.is_changed(&title) => return,
            PromptKind::Playlist(draft) => {
                let (description, is_public) = draft.initial_details();
                (
                    draft.save(title, description, is_public, cx),
                    draft.failure_message(),
                )
            }
            PromptKind::Folder(draft) => (draft.save(title, cx), draft.failure_message()),
            PromptKind::Confirmation(target) => {
                let deleted_playlist = match target {
                    DeletionTarget::Playlist { uuid, .. } => Some(uuid.clone()),
                    _ => None,
                };
                let deletion = target.delete_with_notice(cx);
                self.start(cx, async move |this, cx| {
                    let is_deleted = deletion.await;
                    this.update(cx, |prompt, cx| {
                        prompt.is_busy = false;
                        cx.emit(PromptClosed {
                            deleted_playlist: deleted_playlist.filter(|_| is_deleted),
                        });
                    })
                    .ok();
                });
                return;
            }
        };
        self.start(cx, async move |this, cx| {
            let error = save_task.await.err();
            this.update(cx, |prompt, cx| {
                prompt.is_busy = false;
                match error {
                    None => cx.emit(PromptClosed::default()),
                    Some(kind) => {
                        prompt.error = Some(describe_failure(kind, failure).unwrap_or(failure));
                        cx.notify();
                    }
                }
            })
            .ok();
        });
    }

    fn start(
        &mut self,
        cx: &mut Context<Self>,
        work: impl AsyncFnOnce(WeakEntity<Self>, &mut AsyncApp) + 'static,
    ) {
        self.is_busy = true;
        self.error = None;
        cx.spawn(work).detach();
        cx.notify();
    }

    fn render_actions(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let (confirm_label, confirm_style) = match &self.kind {
            PromptKind::Playlist(_) | PromptKind::Folder(_) if self.text.trim().is_empty() => {
                (SAVE_LABEL, ButtonStyle::Plain)
            }
            PromptKind::Folder(draft) if !draft.is_changed(self.text.trim()) => {
                (SAVE_LABEL, ButtonStyle::Plain)
            }
            PromptKind::Playlist(_) | PromptKind::Folder(_) => (SAVE_LABEL, ButtonStyle::Primary),
            PromptKind::Confirmation(target) => match self.is_busy {
                true => (target.button_labels().1, ButtonStyle::Primary),
                false => (target.button_labels().0, ButtonStyle::Primary),
            },
        };
        let entity = cx.entity().downgrade();
        let confirm = render_button(
            &self.ring,
            "tv-prompt-confirm",
            None,
            Some(confirm_label.into()),
            confirm_style,
            theme,
        )
        .group("tv-prompt-actions")
        .scroller(&self.scroll)
        .on_press(move |_, cx| {
            entity.update(cx, |prompt, cx| prompt.confirm(cx)).ok();
        });
        let entity = cx.entity().downgrade();
        let cancel = render_button(
            &self.ring,
            "tv-prompt-cancel",
            None,
            Some(CANCEL_LABEL.into()),
            ButtonStyle::Plain,
            theme,
        )
        .group("tv-prompt-actions")
        .scroller(&self.scroll)
        .with_default(matches!(self.kind, PromptKind::Confirmation(_)))
        .on_press(move |_, cx| {
            entity
                .update(cx, |prompt, cx| {
                    if !prompt.is_busy {
                        cx.emit(PromptClosed::default());
                    }
                })
                .ok();
        });
        div().flex().gap_4().child(confirm).child(cancel)
    }
}

impl Render for TvPrompt {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let heading = match &self.kind {
            PromptKind::Playlist(draft) => draft.heading(),
            PromptKind::Folder(draft) => draft.heading(),
            PromptKind::Confirmation(target) => target.question(),
        };
        let body = match &self.kind {
            PromptKind::Playlist(_) | PromptKind::Folder(_) => {
                let entity = cx.entity().downgrade();
                let on_edit = Rc::new(move |edit, cx: &mut App| {
                    entity
                        .update(cx, |prompt, cx| prompt.edit(edit, cx))
                        .unwrap_or(false)
                });
                let field = div()
                    .debug_selector(|| "tv-prompt-text".into())
                    .text_size(px(32.))
                    .pb_2()
                    .border_b_2()
                    .border_color(theme.text_muted)
                    .child(self.text.clone());
                let keyboard = render_keyboard(&self.ring, &self.scroll, on_edit, &theme);
                div().flex().flex_col().gap_6().child(field).child(keyboard)
            }
            PromptKind::Confirmation(target) => div()
                .text_size(px(22.))
                .text_color(theme.text_secondary)
                .child(target.consequence()),
        };
        let actions = self.render_actions(&theme, cx);
        div()
            .id("tv-prompt")
            .debug_selector(|| "tv-prompt".into())
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .py(px(EDGE_PADDING_PX))
            .flex()
            .flex_col()
            .gap(px(32.))
            .child(render_page_title(heading.into()))
            .child(
                div()
                    .px(px(EDGE_PADDING_PX))
                    .flex()
                    .flex_col()
                    .gap_8()
                    .child(body)
                    .when_some(self.error, |this, error| {
                        this.child(
                            div()
                                .debug_selector(|| "tv-prompt-error".into())
                                .text_size(px(20.))
                                .text_color(theme.error)
                                .child(error),
                        )
                    })
                    .child(actions),
            )
    }
}
