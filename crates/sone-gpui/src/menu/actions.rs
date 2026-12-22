use gpui_kit::*;
use tidal_client::save_for_later::SaveForLaterRef;
use tidal_client::tidal_api::FavoriteKind;

use super::dialogs::DeletionTarget;
use super::picker::PickerPurpose;
use super::target::{truncate_label, MediaTarget, MenuTarget, TrackTarget};
use super::{FolderDraft, MenuAction, MenuHost, PlaylistDraft};
use crate::collection::{show_failure, HeartTarget, Library, PlaylistItemRemoved};
use crate::navigation::PlaylistFolder;
use crate::save_for_later::SavedForLater;
use crate::share::copy_share_link;
use crate::toast::{ToastKind, Toaster};

impl MenuHost {
    pub(super) fn run_action(
        &mut self,
        action: MenuAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(layer) = self
            .menu
            .as_ref()
            .filter(|layer| layer.busy_action.is_none())
        else {
            return;
        };
        match layer.target.clone() {
            MenuTarget::Track(target) => self.run_track_action(action, *target, window, cx),
            MenuTarget::Media(target) => self.run_media_action(action, target, window, cx),
            MenuTarget::Folder(folder) => self.run_folder_action(action, folder, window, cx),
        }
    }

    fn run_track_action(
        &mut self,
        action: MenuAction,
        target: TrackTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            MenuAction::PlayNext => {
                self.player.update(cx, |player, cx| {
                    player.insert_next(vec![target.track.clone()], cx)
                });
                self.finish(format!("\"{}\" will play next", target.label()), window, cx);
            }
            MenuAction::AddToQueue => {
                self.player.update(cx, |player, cx| {
                    player.add_to_queue(vec![target.track.clone()], cx)
                });
                self.finish(format!("Added \"{}\" to queue", target.label()), window, cx);
            }
            MenuAction::AddToPlaylist => {
                let purpose = PickerPurpose::AddTracks(vec![target.track.id]);
                self.show_panel(action, purpose, window, cx);
            }
            MenuAction::ToggleFavorite => self.toggle_track(target, window, cx),
            MenuAction::ToggleSaveForLater => {
                let (reference, label) = (target.save_reference(), target.label());
                self.toggle_saved(reference, label, window, cx);
            }
            MenuAction::GoToRadio => self.open_radio(target.track, window, cx),
            MenuAction::Share => {
                copy_share_link(target.share_target(), cx);
                self.close(window, cx);
            }
            MenuAction::RemoveFromPlaylist => self.remove_track(target, window, cx),
            _ => {}
        }
    }

    fn run_media_action(
        &mut self,
        action: MenuAction,
        target: MediaTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match (action, &target) {
            (MenuAction::ToggleFavorite, _) => self.toggle_media(target, window, cx),
            (MenuAction::ToggleSaveForLater, _) => {
                let label = truncate_label(target.title());
                self.toggle_saved(target.save_reference(), label, window, cx);
            }
            (MenuAction::TogglePin, _) => {
                if let Some(key) = target.pin_key() {
                    toggle_pin(&key, cx);
                }
                self.close(window, cx);
            }
            (MenuAction::Share, _) => {
                copy_share_link(target.share_target(), cx);
                self.close(window, cx);
            }
            (MenuAction::MoveToFolder, MediaTarget::Playlist { playlist, .. }) => {
                let purpose = PickerPurpose::MovePlaylist(playlist.clone());
                self.show_panel(action, purpose, window, cx);
            }
            (MenuAction::DeletePlaylist, MediaTarget::Playlist { playlist, .. }) => self
                .show_confirmation(
                    DeletionTarget::Playlist {
                        uuid: playlist.uuid.clone(),
                        title: playlist.title.clone(),
                    },
                    window,
                    cx,
                ),
            (
                MenuAction::PlayNow
                | MenuAction::PlayNext
                | MenuAction::AddToQueue
                | MenuAction::AddToPlaylist,
                _,
            ) => self.load_media_tracks(action, target, window, cx),
            _ => {}
        }
    }

    fn run_folder_action(
        &mut self,
        action: MenuAction,
        folder: PlaylistFolder,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            MenuAction::RenameFolder => {
                self.show_folder_dialog(FolderDraft::Existing(folder), window, cx)
            }
            MenuAction::CreatePlaylist => {
                let draft = PlaylistDraft::New {
                    track_ids: Vec::new(),
                    folder_id: Some(folder.id),
                };
                self.show_playlist_dialog(draft, window, cx);
            }
            MenuAction::TogglePin => {
                toggle_pin(&format!("folder-{}", folder.id), cx);
                self.close(window, cx);
            }
            MenuAction::DeleteFolder => {
                let target = DeletionTarget::Folder {
                    id: folder.id,
                    name: folder.name,
                };
                self.show_confirmation(target, window, cx);
            }
            _ => {}
        }
    }

    pub(super) fn finish(
        &mut self,
        message: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        Toaster::show(message, ToastKind::Success, cx);
        self.close(window, cx);
    }

    pub(super) fn show_panel(
        &mut self,
        action: MenuAction,
        purpose: PickerPurpose,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(layer) = self.menu.as_mut() else {
            return;
        };
        layer.panel_action = Some(action);
        let anchor = layer.panel_anchors.borrow().get(&action).copied();
        self.show_picker(purpose, anchor.unwrap_or_default(), true, window, cx);
    }

    fn toggle_track(&mut self, target: TrackTarget, window: &mut Window, cx: &mut Context<Self>) {
        let heart = HeartTarget::for_track(&target.track);
        let label = target.label();
        let is_favorite = self.set_favorite(
            heart.kind,
            heart.id,
            heart.item,
            "Failed to update Loved tracks",
            cx,
        );
        let message = if is_favorite {
            format!("Added \"{label}\" to Loved tracks")
        } else {
            format!("Removed \"{label}\" from Loved tracks")
        };
        self.finish(message, window, cx);
    }

    fn toggle_media(&mut self, target: MediaTarget, window: &mut Window, cx: &mut Context<Self>) {
        let Some((kind, id)) = target.favorite() else {
            return;
        };
        let label = truncate_label(target.title());
        let is_favorite = self.set_favorite(
            kind,
            id,
            target.favorite_item(),
            "Failed to update library",
            cx,
        );
        let message = match (kind, is_favorite) {
            (FavoriteKind::Artist, true) => format!("Following \"{label}\""),
            (FavoriteKind::Artist, false) => format!("Unfollowed \"{label}\""),
            (_, true) => format!("Added \"{label}\" to library"),
            (_, false) => format!("Removed \"{label}\" from library"),
        };
        self.finish(message, window, cx);
    }

    fn toggle_saved(
        &mut self,
        reference: SaveForLaterRef,
        label: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let saved = SavedForLater::global(cx);
        let was_saved = saved.read(cx).is_saved(&reference);
        if let Some(layer) = self.menu.as_mut() {
            layer.frozen_save_state = Some(was_saved);
        }
        self.set_busy(Some(MenuAction::ToggleSaveForLater), cx);
        let change = saved.update(cx, |saved, cx| saved.set_saved(reference, !was_saved, cx));
        cx.spawn_in(window, async move |this, cx| {
            let result = change.await;
            this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(()) if was_saved => Toaster::show(
                        format!("Removed \"{label}\" from Save for Later"),
                        ToastKind::Success,
                        cx,
                    ),
                    Ok(()) => Toaster::show(
                        format!("Saved \"{label}\" for later"),
                        ToastKind::Success,
                        cx,
                    ),
                    Err(kind) => show_failure(kind, "Failed to update Save for Later", cx),
                }
                let is_waiting = this
                    .menu
                    .as_ref()
                    .is_some_and(|layer| layer.busy_action == Some(MenuAction::ToggleSaveForLater));
                if is_waiting {
                    this.close(window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn set_favorite(
        &mut self,
        kind: FavoriteKind,
        id: String,
        item: Option<serde_json::Value>,
        failure: &'static str,
        cx: &mut Context<Self>,
    ) -> bool {
        let library = Library::global(cx);
        let is_favorite = !library.read(cx).is_favorite(kind, &id);
        let edit = library.update(cx, |library, cx| {
            library.set_favorite(kind, &id, item, is_favorite, cx)
        });
        cx.spawn(async move |_, cx| {
            if let Err(kind) = edit.await {
                cx.update(|cx| show_failure(kind, failure, cx));
            }
        })
        .detach();
        is_favorite
    }

    fn remove_track(&mut self, target: TrackTarget, window: &mut Window, cx: &mut Context<Self>) {
        let label = target.label();
        let Some(context) = target.playlist else {
            return;
        };
        let entry = match target.track.to_entry_ref() {
            Ok(entry) => entry,
            Err(error) => {
                show_failure(error.kind(), "Failed to remove track", cx);
                return;
            }
        };
        let removal = PlaylistItemRemoved {
            uuid: context.uuid.clone(),
            item_id: entry.item_id.clone(),
        };
        let edit = Library::global(cx).read(cx).run_edit(
            move |collection| async move {
                collection.remove_playlist_item(&context.uuid, &entry).await
            },
            cx,
        );
        cx.spawn(async move |_, cx| {
            let result = edit.await;
            cx.update(|cx| match result {
                Ok(()) => {
                    Library::global(cx).update(cx, |_, cx| cx.emit(removal));
                    Toaster::show(
                        format!("Removed \"{label}\" from playlist"),
                        ToastKind::Success,
                        cx,
                    );
                }
                Err(kind) => show_failure(kind, "Failed to remove track", cx),
            });
        })
        .detach();
        self.close(window, cx);
    }
}

fn toggle_pin(key: &str, cx: &mut App) {
    Library::global(cx).update(cx, |library, cx| library.toggle_pin(key, cx));
}
