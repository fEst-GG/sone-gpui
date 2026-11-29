mod view;

use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::*;
use sone_core::ErrorKind;
use sone_sync::NewPlaylist;
use tidal_client::tidal_api::OnDupes;

use super::DialogEvent;
use crate::collection::{describe_failure, show_failure, Library, RecentKind};
use crate::navigation::PlaylistSummary;
use crate::toast::{ToastKind, Toaster};

const MAX_DESCRIPTION_LENGTH: usize = 500;
const DESCRIPTION_ROWS: usize = 4;

#[derive(Clone)]
pub enum PlaylistDraft {
    New {
        track_ids: Vec<u64>,
        folder_id: Option<String>,
    },
    Existing(PlaylistSummary),
}

impl PlaylistDraft {
    pub fn heading(&self) -> &'static str {
        match self {
            PlaylistDraft::New { .. } => "Create playlist",
            PlaylistDraft::Existing(_) => "Edit playlist",
        }
    }

    pub fn initial_title(&self) -> String {
        match self {
            PlaylistDraft::New { .. } => String::new(),
            PlaylistDraft::Existing(playlist) => playlist.title.clone(),
        }
    }

    pub fn initial_details(&self) -> (String, bool) {
        match self {
            PlaylistDraft::New { .. } => (String::new(), false),
            PlaylistDraft::Existing(playlist) => (
                playlist.description.clone().unwrap_or_default(),
                playlist.is_public,
            ),
        }
    }

    pub fn failure_message(&self) -> &'static str {
        match self {
            PlaylistDraft::New { .. } => "Failed to create playlist",
            PlaylistDraft::Existing(_) => "Failed to update playlist",
        }
    }

    pub fn save(
        &self,
        title: String,
        description: String,
        is_public: bool,
        cx: &mut App,
    ) -> Task<Result<(), ErrorKind>> {
        match self {
            PlaylistDraft::New {
                track_ids,
                folder_id,
            } => create_playlist(
                title,
                description,
                is_public,
                track_ids.clone(),
                folder_id.clone(),
                cx,
            ),
            PlaylistDraft::Existing(playlist) => {
                update_playlist(playlist.uuid.clone(), title, description, is_public, cx)
            }
        }
    }
}

fn create_playlist(
    title: String,
    description: String,
    is_public: bool,
    track_ids: Vec<u64>,
    folder_id: Option<String>,
    cx: &mut App,
) -> Task<Result<(), ErrorKind>> {
    let draft = NewPlaylist {
        title: title.clone(),
        description,
        is_public,
    };
    let edit = Library::global(cx).read(cx).run_edit(
        move |collection| async move {
            let playlist = collection.create_playlist(&draft).await?;
            let uuid = playlist.uuid;
            let tracks = match track_ids.is_empty() {
                true => Ok(()),
                false => collection
                    .add_tracks(&uuid, &track_ids, OnDupes::Add)
                    .await
                    .map(|_| ()),
            };
            let folder = match &folder_id {
                Some(folder_id) => collection.move_playlist(&uuid, folder_id).await,
                None => Ok(()),
            };
            let to_kind = |result: Result<(), sone_sync::CollectionError>| {
                result.err().map(|error| error.kind())
            };
            Ok((uuid, to_kind(tracks), to_kind(folder)))
        },
        cx,
    );
    cx.spawn(async move |cx| {
        let (uuid, tracks_error, folder_error) = edit.await?;
        cx.update(|cx| {
            Library::global(cx).update(cx, |library, cx| {
                library.push_recent(RecentKind::Playlists, &uuid, cx)
            });
            Toaster::show(
                format!("Created playlist \"{title}\""),
                ToastKind::Success,
                cx,
            );
            if let Some(kind) = tracks_error {
                show_failure(kind, "Failed to add tracks", cx);
            }
            if let Some(kind) = folder_error {
                show_failure(
                    kind,
                    "Playlist created but could not be moved to folder",
                    cx,
                );
            }
        });
        Ok(())
    })
}

fn update_playlist(
    uuid: String,
    title: String,
    description: String,
    is_public: bool,
    cx: &mut App,
) -> Task<Result<(), ErrorKind>> {
    let edit = Library::global(cx).read(cx).run_edit(
        {
            let title = title.clone();
            move |collection| async move {
                collection
                    .update_playlist(&uuid, &title, &description, is_public)
                    .await
            }
        },
        cx,
    );
    cx.spawn(async move |cx| {
        edit.await?;
        cx.update(|cx| {
            Toaster::show(
                format!("Updated playlist \"{title}\""),
                ToastKind::Success,
                cx,
            )
        });
        Ok(())
    })
}

pub struct PlaylistDialog {
    draft: PlaylistDraft,
    title: Entity<InputState>,
    description: Entity<TextareaState>,
    description_text: String,
    is_public: bool,
    is_saving: bool,
    error: Option<&'static str>,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<DialogEvent> for PlaylistDialog {}

impl PlaylistDialog {
    pub fn new(draft: PlaylistDraft, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let title_text = draft.initial_title();
        let (description_text, is_public) = draft.initial_details();
        let title = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Title")
                .default_value(title_text)
        });
        let description = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(DESCRIPTION_ROWS)
                .placeholder("Write a description")
                .default_value(description_text.clone())
        });
        title.update(cx, |title, cx| {
            let end = title.value().len();
            title.focus(window, cx);
            title.set_selected_range(end..end, cx);
        });
        let title_subscription = cx.subscribe(&title, |_, _, _: &InputEvent, cx| cx.notify());
        let description_subscription = cx.subscribe_in(
            &description,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.limit_description(window, cx);
                }
            },
        );
        Self {
            draft,
            title,
            description,
            description_text,
            is_public,
            is_saving: false,
            error: None,
            _subscriptions: [title_subscription, description_subscription],
        }
    }

    fn limit_description(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.description.read(cx).value().to_string();
        if text.chars().count() <= MAX_DESCRIPTION_LENGTH {
            self.description_text = text;
        } else {
            let accepted_text = self.description_text.clone();
            self.description.update(cx, |description, cx| {
                description.set_value(accepted_text, window, cx)
            });
        }
        cx.notify();
    }

    fn title_text(&self, cx: &App) -> String {
        self.title.read(cx).value().trim().to_string()
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let title = self.title_text(cx);
        if title.is_empty() || self.is_saving {
            return;
        }
        self.error = None;
        self.is_saving = true;
        cx.notify();
        let description = self.description_text.trim().to_string();
        let save = self.draft.save(title, description, self.is_public, cx);
        let failure = self.draft.failure_message();
        cx.spawn(async move |this, cx| {
            let error = save.await.err();
            cx.update(|cx| Self::finish(&this, error, failure, cx));
        })
        .detach();
    }

    fn finish(
        dialog: &WeakEntity<Self>,
        error: Option<ErrorKind>,
        failure: &'static str,
        cx: &mut App,
    ) {
        let is_shown = dialog
            .update(cx, |this, cx| match error {
                None => cx.emit(DialogEvent::Completed),
                Some(kind) => this.fail(kind, failure, cx),
            })
            .is_ok();
        if let (Some(kind), false) = (error, is_shown) {
            show_failure(kind, failure, cx);
        }
    }

    fn fail(&mut self, kind: ErrorKind, message: &'static str, cx: &mut Context<Self>) {
        self.is_saving = false;
        self.error = Some(describe_failure(kind, message).unwrap_or(message));
        cx.notify();
    }
}
