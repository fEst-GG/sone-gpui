use gpui_kit::*;
use serde::Deserialize;
use serde_json::json;
use sone_core::ErrorKind;
use sone_services::mcp::{ToolError, ToolResult};
use sone_sync::{NewPlaylist, PlaylistItemRef};
use tidal_client::tidal_api::OnDupes;

use sone_store::Playlist;

use super::library::resolve_own_playlist;
use super::{describe_error, fail, fail_internally, reject, require_user_id};
use crate::backend::AppState;
use crate::collection::{describe_failure, Library, PlaylistItemRemoved, RecentKind};
use crate::menu::{add_tracks_to_playlist, format_add_failure, truncate_label};
use crate::toast::{ToastKind, Toaster};

const MAX_TRACK_IDS: usize = 500;

fn show_failure_notice(kind: ErrorKind, failure: &'static str, cx: &mut App) -> &'static str {
    let message = describe_failure(kind, failure);
    if let Some(message) = message {
        Toaster::show(message, ToastKind::Error, cx);
    }
    message.unwrap_or(failure)
}

fn report_failure(kind: ErrorKind, failure: &'static str, cx: &mut App) -> ToolError {
    fail(show_failure_notice(kind, failure, cx))
}

fn find_own_playlist(uuid: &str, cx: &App) -> Result<Playlist, ToolError> {
    require_user_id(cx).and_then(|user_id| resolve_own_playlist(Some(uuid), None, user_id, cx))
}

fn check_track_ids(track_ids: &[u64], is_empty_allowed: bool) -> Result<(), ToolError> {
    if track_ids.len() > MAX_TRACK_IDS || (track_ids.is_empty() && !is_empty_allowed) {
        return Err(reject(format!(
            "track_ids must hold 1 to {MAX_TRACK_IDS} IDs"
        )));
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CreateArguments {
    name: String,
    description: Option<String>,
    track_ids: Option<Vec<u64>>,
}

pub(super) fn create_playlist(arguments: CreateArguments, cx: &mut App) -> Task<ToolResult> {
    let title = arguments.name.trim().to_string();
    let track_ids = arguments.track_ids.unwrap_or_default();
    let validation = require_user_id(cx)
        .and_then(|_| check_track_ids(&track_ids, true))
        .and_then(|_| match title.is_empty() {
            true => Err(reject("name must not be empty")),
            false => Ok(()),
        });
    if let Err(error) = validation {
        return Task::ready(Err(error));
    }
    let draft = NewPlaylist {
        title: title.clone(),
        description: arguments.description.unwrap_or_default(),
        is_public: false,
    };
    let edit = Library::global(cx).read(cx).run_edit(
        move |collection| async move {
            let uuid = collection.create_playlist(&draft).await?.uuid;
            let added_ids = match track_ids.is_empty() {
                true => Ok(Vec::new()),
                false => {
                    collection
                        .add_tracks(&uuid, &track_ids, OnDupes::Skip)
                        .await
                }
            };
            Ok((uuid, added_ids.map_err(|error| error.kind())))
        },
        cx,
    );
    cx.spawn(async move |cx| {
        let result = edit.await;
        cx.update(|cx| {
            let (uuid, added_ids) =
                result.map_err(|kind| report_failure(kind, "Failed to create playlist", cx))?;
            Library::global(cx).update(cx, |library, cx| {
                library.push_recent(RecentKind::Playlists, &uuid, cx)
            });
            let message = format!("Created playlist \"{title}\"");
            Toaster::show(message, ToastKind::Success, cx);
            match added_ids {
                Ok(added_ids) => {
                    Ok(json!({ "uuid": uuid, "name": title, "trackCount": added_ids.len() }))
                }
                Err(kind) => {
                    let message = show_failure_notice(kind, "Failed to add tracks", cx);
                    let report =
                        format!("Created playlist {uuid} but the tracks were not added: {message}");
                    Err(fail(report))
                }
            }
        })
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct UpdateArguments {
    playlist_uuid: String,
    name: Option<String>,
    description: Option<String>,
}

pub(super) fn update_playlist(arguments: UpdateArguments, cx: &mut App) -> Task<ToolResult> {
    let UpdateArguments {
        playlist_uuid: uuid,
        name,
        description,
    } = arguments;
    let name = name.map(|name| name.trim().to_string());
    let validation = match (&name, &description) {
        (None, None) => Err(reject("name or description is required")),
        (Some(name), _) if name.is_empty() => Err(reject("name must not be empty")),
        _ => find_own_playlist(&uuid, cx),
    };
    let current_playlist = match validation {
        Ok(current_playlist) => current_playlist,
        Err(error) => return Task::ready(Err(error)),
    };
    let title = name.unwrap_or(current_playlist.title);
    let description = description.unwrap_or(current_playlist.description.unwrap_or_default());
    let is_public = current_playlist.is_public;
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
        let result = edit.await;
        cx.update(|cx| {
            result.map_err(|kind| report_failure(kind, "Failed to update playlist", cx))?;
            let message = format!("Updated playlist \"{title}\"");
            Toaster::show(message, ToastKind::Success, cx);
            Ok(json!({ "status": "updated" }))
        })
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DeleteArguments {
    playlist_uuid: String,
}

pub(super) fn delete_playlist(arguments: DeleteArguments, cx: &mut App) -> Task<ToolResult> {
    let Playlist { uuid, title, .. } = match find_own_playlist(&arguments.playlist_uuid, cx) {
        Ok(playlist) => playlist,
        Err(error) => return Task::ready(Err(error)),
    };
    let edit = Library::global(cx).read(cx).run_edit(
        move |collection| async move { collection.delete_playlist(&uuid).await },
        cx,
    );
    cx.spawn(async move |cx| {
        let result = edit.await;
        cx.update(|cx| {
            result.map_err(|kind| report_failure(kind, "Failed to delete playlist", cx))?;
            let message = format!("Deleted \"{}\"", truncate_label(&title));
            Toaster::show(message, ToastKind::Success, cx);
            Ok(json!({ "status": "deleted" }))
        })
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AddArguments {
    playlist_uuid: Option<String>,
    playlist_name: Option<String>,
    track_ids: Vec<u64>,
}

pub(super) fn add_to_playlist(arguments: AddArguments, cx: &mut App) -> Task<ToolResult> {
    let AddArguments {
        playlist_uuid,
        playlist_name,
        track_ids,
    } = arguments;
    let playlist = require_user_id(cx).and_then(|user_id| {
        check_track_ids(&track_ids, false)?;
        let (uuid, name) = (playlist_uuid.as_deref(), playlist_name.as_deref());
        resolve_own_playlist(uuid, name, user_id, cx)
    });
    let Playlist { uuid, title, .. } = match playlist {
        Ok(playlist) => playlist,
        Err(error) => return Task::ready(Err(error)),
    };
    let requested_count = track_ids.len();
    let addition = add_tracks_to_playlist(uuid.clone(), title, track_ids, cx);
    cx.spawn(async move |cx| match addition.await {
        Ok(added_ids) => Ok(json!({
            "uuid": uuid,
            "added": added_ids.len(),
            "skipped_duplicates": requested_count.saturating_sub(added_ids.len()),
        })),
        Err(kind) => {
            Err(cx.update(|cx| report_failure(kind, format_add_failure(requested_count), cx)))
        }
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RemoveArguments {
    playlist_uuid: String,
    index: u32,
}

pub(super) fn remove_track_from_playlist(
    arguments: RemoveArguments,
    cx: &mut App,
) -> Task<ToolResult> {
    let index = arguments.index;
    let uuid = match find_own_playlist(&arguments.playlist_uuid, cx) {
        Ok(playlist) => playlist.uuid,
        Err(error) => return Task::ready(Err(error)),
    };
    let state = AppState::global(cx);
    let lookup = state.spawn({
        let (client, uuid) = (state.tidal_client.clone(), uuid.clone());
        async move {
            let page = client
                .get_playlist_items_page(&uuid, index, 1)
                .await
                .map_err(describe_error)?;
            let etag = page.etag;
            page.items
                .into_iter()
                .find(|item| item.index == index)
                .map(|item| {
                    let track_id = item.track.id;
                    let reference = PlaylistItemRef {
                        index,
                        track_id,
                        etag,
                    };
                    (reference, item.track.title)
                })
                .ok_or_else(|| fail(format!("Playlist {uuid} has no track at index {index}")))
        }
    });
    cx.spawn(async move |cx| {
        let (item, title) = lookup.await.map_err(fail_internally)??;
        let label = truncate_label(&title);
        let edit = cx.update(|cx| {
            let uuid = uuid.clone();
            Library::global(cx).read(cx).run_edit(
                move |collection| async move { collection.remove_playlist_item(&uuid, &item).await },
                cx,
            )
        });
        let result = edit.await;
        cx.update(|cx| {
            result.map_err(|kind| report_failure(kind, "Failed to remove track", cx))?;
            let removal = PlaylistItemRemoved { uuid, index };
            Library::global(cx).update(cx, |_, cx| cx.emit(removal));
            let message = format!("Removed \"{label}\" from playlist");
            Toaster::show(message, ToastKind::Success, cx);
            Ok(json!({ "status": "removed" }))
        })
    })
}
