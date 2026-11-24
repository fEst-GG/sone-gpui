use serde_json::{json, Value};

use super::loading::{to_json, Client, PageError};

const RETAINED_SECTION_FILTER: [&str; 3] = ["PAGE_LINKS_CLOUD", "PAGE_LINKS", "SHORTCUT_LIST"];

pub async fn home_page(client: Client, slug: String) -> Result<Value, PageError> {
    to_json!(client.lock().await.get_home_page(&slug).await)
}

pub async fn home_page_more(
    client: Client,
    slug: String,
    cursor: String,
) -> Result<Value, PageError> {
    let (_, mut sections, next_cursor) = client
        .lock()
        .await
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
    to_json!(client.lock().await.get_page(&api_path).await)
}

pub async fn album_page(client: Client, album_id: u64) -> Result<Value, PageError> {
    to_json!(client.lock().await.get_album_page(album_id).await)
}

pub async fn mix_items(client: Client, mix_id: String) -> Result<Value, PageError> {
    to_json!(client.lock().await.get_mix_items(&mix_id).await)
}

pub async fn artist_page(client: Client, artist_id: u64) -> Result<Value, PageError> {
    client
        .lock()
        .await
        .get_artist_page(artist_id)
        .await
        .map_err(PageError::from)
}

pub async fn artist_top_tracks(
    client: Client,
    artist_id: u64,
    offset: u32,
    limit: u32,
) -> Result<Value, PageError> {
    client
        .lock()
        .await
        .get_artist_top_tracks_all(artist_id, offset, limit)
        .await
        .map_err(PageError::from)
}

pub async fn artist_view_all(
    client: Client,
    artist_id: u64,
    path: String,
    offset: u32,
    limit: u32,
) -> Result<Value, PageError> {
    client
        .lock()
        .await
        .get_artist_view_all(artist_id, &path, offset, limit)
        .await
        .map_err(PageError::from)
}

pub async fn suggestions(client: Client, query: String, limit: u32) -> Result<Value, PageError> {
    let response = client.lock().await.get_suggestions(&query, limit).await;
    serde_json::to_value(response).map_err(PageError::from)
}

pub async fn profile(client: Client, user_id: u64) -> Result<Value, PageError> {
    to_json!(client.lock().await.get_profile(user_id).await)
}

pub async fn user_name(client: Client, user_id: u64) -> Result<Value, PageError> {
    to_json!(client.lock().await.get_user_profile(user_id).await)
}
