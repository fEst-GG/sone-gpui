use serde_json::{json, Value};

use super::loading::{to_json, Client, PageError};
use crate::navigation::LibrarySort;

const RETAINED_SECTION_FILTER: [&str; 3] = ["PAGE_LINKS_CLOUD", "PAGE_LINKS", "SHORTCUT_LIST"];

pub async fn fetch_home_page(client: Client, slug: String) -> Result<Value, PageError> {
    to_json!(client.get_home_page(&slug).await)
}

pub async fn fetch_more_home_sections(
    client: Client,
    slug: String,
    cursor: String,
) -> Result<Value, PageError> {
    let (_, mut sections, next_cursor) = client
        .fetch_v2_home_feed(&slug, Some(&cursor))
        .await
        .map_err(PageError::from)?;
    sections.retain(|section| {
        !section.title.trim().is_empty()
            && !RETAINED_SECTION_FILTER.contains(&section.section_type.as_str())
    });
    let sections = serde_json::to_value(sections).map_err(PageError::from)?;
    Ok(json!({ "tabs": [], "sections": sections, "cursor": next_cursor }))
}

pub async fn fetch_page(client: Client, api_path: String) -> Result<Value, PageError> {
    to_json!(client.get_page(&api_path).await)
}

pub async fn fetch_album_page(client: Client, album_id: u64) -> Result<Value, PageError> {
    to_json!(client.get_album_page(album_id).await)
}

pub async fn fetch_mix_items(client: Client, mix_id: String) -> Result<Value, PageError> {
    to_json!(client.get_mix_items(&mix_id).await)
}

pub async fn fetch_artist_page(client: Client, artist_id: u64) -> Result<Value, PageError> {
    client
        .get_artist_page(artist_id)
        .await
        .map_err(PageError::from)
}

pub async fn fetch_artist_top_tracks(
    client: Client,
    artist_id: u64,
    offset: u32,
    limit: u32,
) -> Result<Value, PageError> {
    client
        .get_artist_top_tracks_all(artist_id, offset, limit)
        .await
        .map_err(PageError::from)
}

pub async fn fetch_artist_view_all(
    client: Client,
    artist_id: u64,
    path: String,
    offset: u32,
    limit: u32,
) -> Result<Value, PageError> {
    client
        .get_artist_view_all(artist_id, &path, offset, limit)
        .await
        .map_err(PageError::from)
}

pub async fn fetch_search_results(
    client: Client,
    query: String,
    limit: u32,
) -> Result<Value, PageError> {
    to_json!(client.search(&query, limit).await)
}

pub async fn fetch_suggestions(
    client: Client,
    query: String,
    limit: u32,
) -> Result<Value, PageError> {
    let response = client.get_suggestions(&query, limit).await;
    serde_json::to_value(response).map_err(PageError::from)
}

pub async fn fetch_feed(client: Client, user_id: u64) -> Result<Value, PageError> {
    to_json!(client.fetch_feed(user_id).await)
}

pub async fn mark_feed_seen(client: Client, user_id: u64) -> Result<Value, PageError> {
    client
        .mark_feed_seen(user_id)
        .await
        .map(|()| Value::Null)
        .map_err(PageError::from)
}

pub async fn fetch_profile(client: Client, user_id: u64) -> Result<Value, PageError> {
    to_json!(client.get_profile(user_id).await)
}

pub async fn fetch_user_name(client: Client, user_id: u64) -> Result<Value, PageError> {
    to_json!(client.get_user_profile(user_id).await)
}

pub async fn fetch_session_user_id(client: Client) -> Option<u64> {
    client.user_id()
}

pub async fn fetch_favorites_page(
    client: Client,
    kind: crate::navigation::LibraryFilter,
    user_id: u64,
    offset: u32,
    limit: u32,
    sort: LibrarySort,
) -> Result<Value, PageError> {
    use crate::navigation::LibraryFilter;
    match kind {
        LibraryFilter::Albums => to_json!(
            client
                .get_favorite_albums(user_id, offset, limit, sort.order, sort.direction())
                .await
        ),
        LibraryFilter::Artists => to_json!(
            client
                .get_favorite_artists(user_id, offset, limit, sort.order, sort.direction())
                .await
        ),
        LibraryFilter::Mixes => to_json!(
            client
                .get_favorite_mixes(offset, limit, sort.order, sort.direction())
                .await
        ),
        LibraryFilter::Playlists => Err(PageError::from("playlists use folder pages".to_string())),
    }
}

pub async fn fetch_folder_page(
    client: Client,
    folder_id: String,
    offset: u32,
    limit: u32,
    cursor: String,
    sort: LibrarySort,
) -> Result<Value, PageError> {
    client
        .get_playlist_folders(tidal_client::tidal_api::PlaylistFolderQuery {
            folder_id: &folder_id,
            include_only: "",
            offset,
            limit,
            order: sort.order,
            order_direction: sort.direction(),
            cursor: &cursor,
        })
        .await
        .map_err(PageError::from)
}
