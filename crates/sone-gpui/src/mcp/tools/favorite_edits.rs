use gpui_kit::*;
use serde::Deserialize;
use serde_json::{json, Value};
use sone_services::mcp::ToolResult;
use tidal_client::tidal_api::{FavoriteKind, TidalClient};

use super::{fail, require_user_id};
use crate::backend::AppState;
use crate::collection::{describe_failure, Library};
use crate::toast::{ToastKind, Toaster};

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum FavoriteAction {
    Add,
    Remove,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FavoriteArguments {
    id: u64,
    action: FavoriteAction,
}

struct FavoriteNotices {
    added_message: &'static str,
    removed_message: &'static str,
    failure_message: &'static str,
}

const TRACK_NOTICES: FavoriteNotices = FavoriteNotices {
    added_message: "Added to Loved tracks",
    removed_message: "Removed from Loved tracks",
    failure_message: "Failed to update Loved tracks",
};

const ALBUM_NOTICES: FavoriteNotices = FavoriteNotices {
    added_message: "Added to library",
    removed_message: "Removed from library",
    failure_message: "Failed to update library",
};

const ARTIST_NOTICES: FavoriteNotices = FavoriteNotices {
    added_message: "Following artist",
    removed_message: "Unfollowed artist",
    failure_message: "Failed to update library",
};

async fn fetch_item(client: TidalClient, kind: FavoriteKind, id: u64) -> Option<Value> {
    match kind {
        FavoriteKind::Track => client.get_track(id).await.ok(),
        FavoriteKind::Album => client
            .get_album_detail(id)
            .await
            .ok()
            .and_then(|album| serde_json::to_value(album).ok()),
        _ => client
            .get_artist_detail(id)
            .await
            .ok()
            .and_then(|artist| serde_json::to_value(artist).ok()),
    }
}

fn set_favorite(
    kind: FavoriteKind,
    arguments: FavoriteArguments,
    notices: &'static FavoriteNotices,
    cx: &mut App,
) -> Task<ToolResult> {
    if let Err(error) = require_user_id(cx) {
        return Task::ready(Err(error));
    }
    let FavoriteArguments { id, action } = arguments;
    let is_favorite = action == FavoriteAction::Add;
    let state = AppState::global(cx);
    let item = is_favorite.then(|| state.spawn(fetch_item(state.tidal_client.clone(), kind, id)));
    cx.spawn(async move |cx| {
        let item = match item {
            Some(request) => request.await.ok().flatten(),
            None => None,
        };
        let edit = cx.update(|cx| {
            Library::global(cx).update(cx, |library, cx| {
                library.set_favorite(kind, &id.to_string(), item, is_favorite, cx)
            })
        });
        let result = edit.await;
        cx.update(|cx| match result {
            Ok(()) => {
                let (message, status) = match is_favorite {
                    true => (notices.added_message, "add"),
                    false => (notices.removed_message, "remove"),
                };
                Toaster::show(message, ToastKind::Success, cx);
                Ok(json!({ "status": status, "id": id }))
            }
            Err(kind) => {
                let message = describe_failure(kind, notices.failure_message);
                if let Some(message) = message {
                    Toaster::show(message, ToastKind::Error, cx);
                }
                Err(fail(message.unwrap_or(notices.failure_message)))
            }
        })
    })
}

pub(super) fn favorite_track(arguments: FavoriteArguments, cx: &mut App) -> Task<ToolResult> {
    set_favorite(FavoriteKind::Track, arguments, &TRACK_NOTICES, cx)
}

pub(super) fn favorite_album(arguments: FavoriteArguments, cx: &mut App) -> Task<ToolResult> {
    set_favorite(FavoriteKind::Album, arguments, &ALBUM_NOTICES, cx)
}

pub(super) fn favorite_artist(arguments: FavoriteArguments, cx: &mut App) -> Task<ToolResult> {
    set_favorite(FavoriteKind::Artist, arguments, &ARTIST_NOTICES, cx)
}
