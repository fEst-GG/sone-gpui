use gpui_kit::*;
use sone_store::OfflineCollection;
use tidal_client::tidal_api::FavoriteKind;

use super::PlaylistView;
use crate::appearance::DerivedTheme;
use crate::collection::{show_failure, toggle_favorite, Library};
use crate::menu::{MediaTarget, MenuAnchor, MenuHost, MenuTarget, PlaylistDraft};
use crate::offline::DownloadToggle;
use crate::pages::controls::ActionButton;
use crate::pages::detail_header::ControlSet;
use crate::playback::is_video;
use crate::share::{copy_share_link, ShareTarget};
use crate::toast::{ToastKind, Toaster};

impl PlaylistView {
    pub(super) fn render_actions(
        &self,
        controls: ControlSet,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let actions = div().flex().items_end().gap_6();
        match controls {
            ControlSet::Play => actions.child(self.render_more(theme, cx)),
            ControlSet::Essential => actions
                .child(self.render_download())
                .child(self.render_more(theme, cx)),
            ControlSet::All => {
                let actions = match self.is_user_playlist {
                    true => actions
                        .child(self.render_edit(theme, cx))
                        .child(self.render_access(theme, cx)),
                    false => actions.child(self.render_favorite(theme, cx)),
                };
                actions
                    .child(self.render_download())
                    .child(self.render_share(theme, cx))
                    .child(self.render_more(theme, cx))
            }
        }
    }

    fn render_edit(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Stateful<Div> {
        ActionButton::new("icons/pencil.svg", "Edit")
            .tooltip("Edit playlist")
            .selector("playlist-Edit")
            .build(theme)
            .on_click(cx.listener(|this, _, window, cx| {
                let draft = PlaylistDraft::Existing(this.playlist.clone());
                MenuHost::open_playlist_dialog(draft, window, cx);
            }))
    }

    fn render_share(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Stateful<Div> {
        ActionButton::new("icons/share.svg", "Share")
            .tooltip("Copy share link")
            .selector("playlist-Share")
            .build(theme)
            .on_click(cx.listener(|this, _, _, cx| {
                copy_share_link(ShareTarget::Playlist(&this.playlist.uuid), cx);
            }))
    }

    fn render_more(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Stateful<Div> {
        ActionButton::new("icons/ellipsis.svg", "More")
            .tooltip("More options")
            .selector("playlist-More")
            .build(theme)
            .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                let target = MenuTarget::Media(MediaTarget::Playlist {
                    playlist: this.playlist.clone(),
                    is_user_playlist: this.is_user_playlist,
                });
                MenuHost::open(target, MenuAnchor::Cursor(event.position()), window, cx);
            }))
    }

    fn render_download(&self) -> DownloadToggle {
        let tracks = self.tracks.iter().filter(|track| !is_video(track));
        DownloadToggle::for_header(
            OfflineCollection::Playlist(self.playlist.uuid.clone()),
            self.playlist.title.clone(),
            (!self.is_loading && self.error.is_none())
                .then(|| tracks.map(|track| track.id).collect()),
        )
    }

    fn render_favorite(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Stateful<Div> {
        let is_favorite = Library::global(cx)
            .read(cx)
            .is_favorite(FavoriteKind::Playlist, &self.playlist.uuid);
        let action = if is_favorite {
            ActionButton::new("icons/heart-filled.svg", "Added")
                .tooltip("Remove from favorites")
                .with_active(true)
                .selector("playlist-Added")
        } else {
            ActionButton::new("icons/heart.svg", "Add")
                .tooltip("Add to favorites")
                .selector("playlist-Add")
        };
        action.build(theme).on_click(cx.listener(|this, _, _, cx| {
            toggle_favorite(
                FavoriteKind::Playlist,
                &this.playlist.uuid,
                None,
                "Failed to update library",
                cx,
            );
        }))
    }

    fn render_access(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Stateful<Div> {
        let action = if self.playlist.is_public {
            ActionButton::new("icons/lock-open.svg", "Public")
                .tooltip("Make private")
                .with_active(true)
                .selector("playlist-Public")
        } else {
            ActionButton::new("icons/lock.svg", "Private")
                .tooltip("Make public")
                .selector("playlist-Private")
        };
        action
            .build(theme)
            .on_click(cx.listener(|this, _, _, cx| this.toggle_access(cx)))
    }

    fn toggle_access(&mut self, cx: &mut Context<Self>) {
        let is_public = !self.playlist.is_public;
        self.playlist.is_public = is_public;
        cx.notify();
        let playlist = self.playlist.clone();
        let edit = Library::global(cx).read(cx).run_edit(
            move |collection| async move {
                collection
                    .update_playlist(
                        &playlist.uuid,
                        &playlist.title,
                        playlist.description.as_deref().unwrap_or_default(),
                        is_public,
                    )
                    .await
            },
            cx,
        );
        cx.spawn(async move |this, cx| {
            let result = edit.await;
            cx.update(|cx| match result {
                Ok(()) => {
                    let message = if is_public {
                        "Playlist is now public"
                    } else {
                        "Playlist is now private"
                    };
                    Toaster::show(message, ToastKind::Success, cx);
                }
                Err(kind) => show_failure(kind, "Failed to update playlist", cx),
            });
            if result.is_err() {
                this.update(cx, |this, cx| {
                    this.playlist.is_public = !is_public;
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }
}
