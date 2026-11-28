use std::time::Duration;

use gpui_kit::*;
use sone_core::ErrorKind;
use sone_store::ROOT_FOLDER_ID;
use tidal_client::tidal_api::OnDupes;

use super::{Picker, PickerEvent, PickerPurpose};
use crate::collection::{describe_failure, show_failure, Library, RecentKind};
use crate::menu::target::truncate_playlist_label;
use crate::navigation::PlaylistSummary;
use crate::toast::{ToastAction, ToastKind, Toaster};

const CLOSE_DELAY: Duration = Duration::from_millis(500);
const DUPLICATE_TOAST_DURATION: Duration = Duration::from_secs(6);

fn format_track_count(count: usize) -> String {
    if count == 1 {
        "1 track".to_string()
    } else {
        format!("{count} tracks")
    }
}

fn list_skipped_ids(requested_ids: &[u64], added_ids: &[u64]) -> Vec<u64> {
    let mut unmatched_ids = added_ids.to_vec();
    requested_ids
        .iter()
        .copied()
        .filter(
            |id| match unmatched_ids.iter().position(|added| added == id) {
                Some(position) => {
                    unmatched_ids.remove(position);
                    false
                }
                None => true,
            },
        )
        .collect()
}

impl Picker {
    pub(super) fn choose(&mut self, id: String, title: String, cx: &mut Context<Self>) {
        if self.busy_id.is_some() || self.chosen_ids.contains(&id) {
            return;
        }
        self.error = None;
        self.busy_id = Some(id.clone());
        cx.notify();
        match self.purpose.clone() {
            PickerPurpose::AddTracks(track_ids) => self.add_tracks(id, title, track_ids, cx),
            PickerPurpose::MovePlaylist(playlist) => self.move_playlist(id, title, playlist, cx),
        }
    }

    fn add_tracks(
        &mut self,
        uuid: String,
        title: String,
        track_ids: Vec<u64>,
        cx: &mut Context<Self>,
    ) {
        let failure = format_add_failure(track_ids.len());
        let added = add_tracks_to_playlist(uuid.clone(), title, track_ids, cx);
        cx.spawn(async move |this, cx| {
            let error = added.await.err();
            cx.update(|cx| Self::finish(&this, &uuid, error, failure, cx));
        })
        .detach();
    }

    fn move_playlist(
        &mut self,
        folder_id: String,
        folder_name: String,
        playlist: PlaylistSummary,
        cx: &mut Context<Self>,
    ) {
        let edit = Library::global(cx).read(cx).run_edit(
            {
                let (uuid, folder_id) = (playlist.uuid.clone(), folder_id.clone());
                move |collection| async move { collection.move_playlist(&uuid, &folder_id).await }
            },
            cx,
        );
        cx.spawn(async move |this, cx| {
            let error = edit.await.err();
            cx.update(|cx| {
                if error.is_none() {
                    let is_root = folder_id == ROOT_FOLDER_ID;
                    if !is_root {
                        push_recent(RecentKind::Folders, &folder_id, cx);
                    }
                    let folder_name = (!is_root).then_some(folder_name.as_str());
                    show_moved_toast(&playlist.title, folder_name, cx);
                }
                Self::finish(&this, &folder_id, error, "Failed to move playlist", cx);
            });
        })
        .detach();
    }

    fn finish(
        picker: &WeakEntity<Self>,
        id: &str,
        error: Option<ErrorKind>,
        failure: &'static str,
        cx: &mut App,
    ) {
        let is_shown = picker
            .update(cx, |this, cx| this.show_outcome(id, error, failure, cx))
            .is_ok();
        if let (Some(kind), false) = (error, is_shown) {
            show_failure(kind, failure, cx);
        }
    }

    fn show_outcome(
        &mut self,
        id: &str,
        error: Option<ErrorKind>,
        failure: &'static str,
        cx: &mut Context<Self>,
    ) {
        self.busy_id = None;
        match error {
            None => {
                self.chosen_ids.insert(id.to_string());
                self._close_task = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(CLOSE_DELAY).await;
                    this.update(cx, |_, cx| cx.emit(PickerEvent::Closed)).ok();
                }));
            }
            Some(kind) => self.error = Some(describe_failure(kind, failure).unwrap_or(failure)),
        }
        cx.notify();
    }
}

pub fn format_add_failure(count: usize) -> &'static str {
    if count > 1 {
        "Failed to add tracks"
    } else {
        "Failed to add track"
    }
}

pub fn add_tracks_to_playlist(
    uuid: String,
    title: String,
    track_ids: Vec<u64>,
    cx: &mut App,
) -> Task<Result<Vec<u64>, ErrorKind>> {
    let edit = Library::global(cx).read(cx).run_edit(
        {
            let (uuid, track_ids) = (uuid.clone(), track_ids.clone());
            move |collection| async move {
                collection
                    .add_tracks(&uuid, &track_ids, OnDupes::Skip)
                    .await
            }
        },
        cx,
    );
    cx.spawn(async move |cx| {
        let added_ids = edit.await?;
        cx.update(|cx| {
            push_recent(RecentKind::Playlists, &uuid, cx);
            show_added_toast(uuid, &title, &track_ids, &added_ids, cx);
        });
        Ok(added_ids)
    })
}

fn push_recent(kind: RecentKind, id: &str, cx: &mut App) {
    Library::global(cx).update(cx, |library, cx| library.push_recent(kind, id, cx));
}

pub fn show_moved_toast(title: &str, folder_name: Option<&str>, cx: &mut App) {
    let label = truncate_playlist_label(title);
    let message = match folder_name {
        Some(name) => format!("Moved \"{label}\" to \"{}\"", truncate_playlist_label(name)),
        None => format!("Moved \"{label}\" to Playlists"),
    };
    Toaster::show(message, ToastKind::Success, cx);
}

fn show_added_toast(uuid: String, title: &str, track_ids: &[u64], added_ids: &[u64], cx: &mut App) {
    let label = truncate_playlist_label(title);
    let skipped_ids = list_skipped_ids(track_ids, added_ids);
    let is_single = track_ids.len() == 1;
    if skipped_ids.is_empty() {
        let message = if is_single {
            format!("Added to \"{label}\"")
        } else {
            format!("Added {} tracks to \"{label}\"", track_ids.len())
        };
        Toaster::show(message, ToastKind::Success, cx);
        return;
    }
    let (message, action_label) = if added_ids.is_empty() {
        (format!("Already in \"{label}\""), "Add anyway")
    } else {
        (
            format!(
                "Added {} to \"{label}\" · {} already there",
                format_track_count(added_ids.len()),
                skipped_ids.len()
            ),
            "Add them too",
        )
    };
    let action = ToastAction {
        label: action_label.into(),
        on_click: Box::new(move |cx| add_duplicates(uuid, label, skipped_ids, is_single, cx)),
    };
    Toaster::show_with_action(
        message,
        ToastKind::Info,
        DUPLICATE_TOAST_DURATION,
        action,
        cx,
    );
}

fn add_duplicates(uuid: String, label: String, track_ids: Vec<u64>, is_single: bool, cx: &mut App) {
    let count = track_ids.len();
    let edit =
        Library::global(cx).read(cx).run_edit(
            move |collection| async move {
                collection.add_tracks(&uuid, &track_ids, OnDupes::Add).await
            },
            cx,
        );
    cx.spawn(async move |cx| {
        let result = edit.await;
        cx.update(|cx| match result {
            Ok(_) => {
                let message = if is_single {
                    format!("Added to \"{label}\" again")
                } else {
                    format!("Added {} again to \"{label}\"", format_track_count(count))
                };
                Toaster::show(message, ToastKind::Success, cx);
            }
            Err(kind) => {
                show_failure(kind, format_add_failure(count), cx);
            }
        });
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::list_skipped_ids;

    #[test]
    fn repeats_are_matched_one_by_one() {
        assert_eq!(list_skipped_ids(&[1, 2, 2, 3], &[2, 3]), vec![1, 2]);
        assert!(list_skipped_ids(&[1, 2], &[1, 2]).is_empty());
    }
}
