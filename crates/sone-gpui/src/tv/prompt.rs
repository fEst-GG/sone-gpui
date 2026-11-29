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
use crate::menu::{DeletionTarget, DialogRequest, PlaylistDraft};

const CANCEL_LABEL: &str = "Cancel";
const SAVE_LABEL: &str = "Save";

pub struct PromptClosed;

enum PromptKind {
    Playlist(PlaylistDraft),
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
        if self.is_busy {
            return;
        }
        let title = self.text.trim().to_string();
        let task = match &self.kind {
            PromptKind::Playlist(_) if title.is_empty() => return,
            PromptKind::Playlist(draft) => {
                let (description, is_public) = draft.initial_details();
                let failure = draft.failure_message();
                let save = draft.save(title, description, is_public, cx);
                cx.spawn(async move |this, cx| {
                    let error = save.await.err();
                    this.update(cx, |prompt, cx| match error {
                        None => {
                            prompt.is_busy = false;
                            cx.emit(PromptClosed);
                        }
                        Some(kind) => {
                            prompt.is_busy = false;
                            prompt.error = Some(describe_failure(kind, failure).unwrap_or(failure));
                            cx.notify();
                        }
                    })
                    .ok();
                })
            }
            PromptKind::Confirmation(target) => {
                let deletion = target.delete_with_notice(cx);
                cx.spawn(async move |this, cx| {
                    deletion.await;
                    this.update(cx, |prompt, cx| {
                        prompt.is_busy = false;
                        cx.emit(PromptClosed);
                    })
                    .ok();
                })
            }
        };
        self.is_busy = true;
        self.error = None;
        task.detach();
        cx.notify();
    }

    fn render_actions(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let (confirm_label, confirm_style) = match &self.kind {
            PromptKind::Playlist(_) if self.text.trim().is_empty() => {
                (SAVE_LABEL, ButtonStyle::Plain)
            }
            PromptKind::Playlist(_) => (SAVE_LABEL, ButtonStyle::Primary),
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
                        cx.emit(PromptClosed);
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
        let (heading, body) = match &self.kind {
            PromptKind::Playlist(draft) => {
                let entity = cx.entity().downgrade();
                let on_edit = Rc::new(move |edit, cx: &mut App| {
                    entity
                        .update(cx, |prompt, cx| prompt.edit(edit, cx))
                        .unwrap_or(false)
                });
                let field = div()
                    .debug_selector(|| "tv-prompt-text".into())
                    .text_size(px(32.))
                    .child(self.text.clone());
                let keyboard = render_keyboard(&self.ring, &self.scroll, on_edit, &theme);
                (
                    draft.heading(),
                    div().flex().flex_col().gap_6().child(field).child(keyboard),
                )
            }
            PromptKind::Confirmation(target) => (
                target.question(),
                div()
                    .text_size(px(22.))
                    .text_color(theme.text_secondary)
                    .child(target.consequence()),
            ),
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
