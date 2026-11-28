use std::collections::HashSet;

use gpui_kit::*;
use serde::Deserialize;
use serde_json::{json, Value};
use sone_services::mcp::{ToolError, ToolResult};
use sone_store::{Favorite, Playlist};
use tidal_client::tidal_api::{FavoriteKind, TidalAlbumDetail, TidalArtist, TidalTrack};

use super::catalog::TrackArguments;
use super::{
    check_playlist_uuid, describe_error, fail, fail_internally, reject, require_user_id,
    spawn_request, NoArguments,
};
use crate::backend::AppState;
use crate::collection::Library;
use crate::mcp::sanitize::{
    summarize_album, summarize_artist, summarize_favorite, summarize_playlist, summarize_track,
    summarize_tracks,
};

const DEFAULT_PAGE_SIZE: u32 = 50;
const MAX_PAGE_SIZE: u32 = 100;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PageArguments {
    limit: Option<u32>,
    offset: Option<u32>,
}

fn read_favorites(
    kind: FavoriteKind,
    key: &'static str,
    arguments: PageArguments,
    summarize: fn(&Favorite) -> Value,
    cx: &mut App,
) -> Task<ToolResult> {
    if let Err(error) = require_user_id(cx) {
        return Task::ready(Err(error));
    }
    let limit = arguments
        .limit
        .unwrap_or(DEFAULT_PAGE_SIZE)
        .min(MAX_PAGE_SIZE);
    let offset = arguments.offset.unwrap_or(0);
    let state = AppState::global(cx);
    let store = state.collection.store().clone();
    let request = state.spawn(async move { store.favorites(kind) });
    cx.spawn(async move |_| {
        let favorites = request
            .await
            .map_err(fail_internally)?
            .map_err(fail_internally)?;
        let items: Vec<Value> = favorites
            .iter()
            .skip(offset as usize)
            .take(limit as usize)
            .map(summarize)
            .collect();
        Ok(json!({
            key: items,
            "total": favorites.len(),
            "offset": offset,
            "limit": limit,
        }))
    })
}

pub(super) fn get_favorite_tracks(arguments: PageArguments, cx: &mut App) -> Task<ToolResult> {
    let summarize =
        |favorite: &Favorite| summarize_favorite::<TidalTrack>(favorite, summarize_track);
    read_favorites(FavoriteKind::Track, "tracks", arguments, summarize, cx)
}

pub(super) fn get_favorite_albums(arguments: PageArguments, cx: &mut App) -> Task<ToolResult> {
    let summarize =
        |favorite: &Favorite| summarize_favorite::<TidalAlbumDetail>(favorite, summarize_album);
    read_favorites(FavoriteKind::Album, "albums", arguments, summarize, cx)
}

pub(super) fn get_favorite_artists(arguments: PageArguments, cx: &mut App) -> Task<ToolResult> {
    let summarize =
        |favorite: &Favorite| summarize_favorite::<TidalArtist>(favorite, summarize_artist);
    read_favorites(FavoriteKind::Artist, "artists", arguments, summarize, cx)
}

pub(super) fn is_track_favorited(arguments: TrackArguments, cx: &mut App) -> Task<ToolResult> {
    let result = require_user_id(cx).map(|_| {
        let id = arguments.track_id.to_string();
        let is_favorite = Library::global(cx)
            .read(cx)
            .is_favorite(FavoriteKind::Track, &id);
        json!({ "favorited": is_favorite })
    });
    Task::ready(result)
}

pub(super) fn list_library_playlists(cx: &App) -> Vec<Playlist> {
    let library = Library::global(cx).read(cx);
    let mut playlists = library.list_own_playlists(None);
    let mut known_uuids: HashSet<String> = playlists.iter().map(|p| p.uuid.clone()).collect();
    for favorite in library.favorites(FavoriteKind::Playlist).iter() {
        if !known_uuids.insert(favorite.id.clone()) {
            continue;
        }
        let item = &favorite.item;
        playlists.push(Playlist {
            uuid: favorite.id.clone(),
            title: item["title"].as_str().unwrap_or_default().to_string(),
            number_of_tracks: item["numberOfTracks"].as_u64().map(|count| count as u32),
            ..Playlist::default()
        });
    }
    playlists
}

pub(super) fn find_playlist(uuid: &str, cx: &App) -> Option<Playlist> {
    list_library_playlists(cx)
        .into_iter()
        .find(|playlist| playlist.uuid == uuid)
}

fn find_by_name(name: Option<&str>, playlists: Vec<Playlist>) -> Result<Playlist, ToolError> {
    let name = name
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .ok_or_else(|| reject("playlist_uuid or playlist_name is required"))?;
    let needle = name.to_lowercase();
    let mut matches: Vec<Playlist> = playlists
        .into_iter()
        .filter(|playlist| playlist.title.to_lowercase() == needle)
        .collect();
    match matches.len() {
        0 => Err(fail(format!("Playlist not found: {name}"))),
        1 => Ok(matches.remove(0)),
        _ => {
            let candidates: Vec<String> = matches
                .iter()
                .map(|playlist| format!("{} ({})", playlist.uuid, playlist.title))
                .collect();
            let candidates = candidates.join(", ");
            let message = format!(
                "Several playlists are named \"{name}\": {candidates}. Pass playlist_uuid instead."
            );
            Err(fail(message))
        }
    }
}

fn trim_uuid(uuid: Option<&str>) -> Result<Option<&str>, ToolError> {
    let uuid = uuid.map(str::trim).filter(|uuid| !uuid.is_empty());
    uuid.map(check_playlist_uuid).transpose()
}

pub(super) fn resolve_playlist(
    uuid: Option<&str>,
    name: Option<&str>,
    cx: &App,
) -> Result<String, ToolError> {
    match trim_uuid(uuid)? {
        Some(uuid) => Ok(uuid.to_string()),
        None => find_by_name(name, list_library_playlists(cx)).map(|playlist| playlist.uuid),
    }
}

pub(super) fn resolve_own_playlist(
    uuid: Option<&str>,
    name: Option<&str>,
    user_id: u64,
    cx: &App,
) -> Result<Playlist, ToolError> {
    let mut own_playlists = list_library_playlists(cx);
    own_playlists.retain(|playlist| playlist.creator_id == Some(user_id));
    let Some(uuid) = trim_uuid(uuid)? else {
        return find_by_name(name, own_playlists);
    };
    own_playlists
        .into_iter()
        .find(|playlist| playlist.uuid == uuid)
        .ok_or_else(|| fail(format!("No playlist of yours has uuid {uuid}")))
}

pub(super) fn get_user_playlists(_: NoArguments, cx: &mut App) -> Task<ToolResult> {
    let result = require_user_id(cx).map(|_| {
        let playlists: Vec<Value> = list_library_playlists(cx)
            .iter()
            .map(summarize_playlist)
            .collect();
        json!({ "playlists": playlists })
    });
    Task::ready(result)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PlaylistArguments {
    playlist_uuid: Option<String>,
    playlist_name: Option<String>,
}

pub(super) fn get_playlist_tracks(arguments: PlaylistArguments, cx: &mut App) -> Task<ToolResult> {
    let uuid = require_user_id(cx).and_then(|_| {
        resolve_playlist(
            arguments.playlist_uuid.as_deref(),
            arguments.playlist_name.as_deref(),
            cx,
        )
    });
    let uuid = match uuid {
        Ok(uuid) => uuid,
        Err(error) => return Task::ready(Err(error)),
    };
    spawn_request(cx, move |client| async move {
        let tracks = client
            .get_playlist_tracks(&uuid)
            .await
            .map_err(describe_error)?;
        Ok(json!({ "tracks": summarize_tracks(&tracks), "uuid": uuid }))
    })
}
