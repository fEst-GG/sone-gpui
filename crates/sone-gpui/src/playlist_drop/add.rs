use gpui_kit::*;
use sone_core::ErrorKind;

use super::{DragSource, PlaylistDrag};
use crate::backend::AppState;
use crate::collection::show_failure;
use crate::menu::{add_tracks_to_playlist, format_add_failure, MediaTarget};

pub fn add_dropped(drag: &PlaylistDrag, uuid: String, title: String, cx: &mut App) {
    match drag.source {
        DragSource::Track(track_id) => {
            let added = add_tracks_to_playlist(uuid, title, vec![track_id], cx);
            cx.spawn(async move |cx| {
                if let Err(kind) = added.await {
                    cx.update(|cx| show_failure(kind, format_add_failure(1), cx));
                }
            })
            .detach();
        }
        DragSource::Album(album_id) => {
            let album = MediaTarget::Album {
                album_id,
                title: drag.label.to_string(),
            };
            let client = AppState::global(cx).tidal_client.clone();
            let request = AppState::global(cx).spawn(album.load_tracks(client));
            cx.spawn(async move |cx| {
                let Some(Ok(tracks)) = request.await.ok() else {
                    cx.update(|cx| show_failure(ErrorKind::Internal, "Failed to load tracks", cx));
                    return;
                };
                if tracks.is_empty() {
                    return;
                }
                let track_ids: Vec<u64> = tracks.iter().map(|track| track.id).collect();
                let failure = format_add_failure(track_ids.len());
                let added = cx.update(|cx| add_tracks_to_playlist(uuid, title, track_ids, cx));
                if let Err(kind) = added.await {
                    cx.update(|cx| show_failure(kind, failure, cx));
                }
            })
            .detach();
        }
    }
}
