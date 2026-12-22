use serde::Deserialize;
use serde_json::{json, Value};
use sone_core::SoneError;

use super::check_id;
use super::conditional::read_etag;
use super::transport::check_status;
use super::{parse_playlist_items, TidalClient, TidalTrack};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistEntryRef {
    pub track_id: u64,
    pub item_id: String,
    pub is_video: bool,
}

impl TidalTrack {
    pub fn to_entry_ref(&self) -> Result<PlaylistEntryRef, SoneError> {
        let item_id = self.item_uuid.as_deref().ok_or(SoneError::InvalidId)?;
        Ok(PlaylistEntryRef {
            track_id: self.id,
            item_id: check_id(item_id)?.to_string(),
            is_video: self.item_type.as_deref() == Some("video"),
        })
    }
}

#[derive(Debug, Clone)]
pub struct PlaylistItemsPage {
    pub items: Vec<TidalTrack>,
    pub total_number_of_items: u32,
    pub etag: Option<String>,
}

fn build_removal_body(entry: &PlaylistEntryRef) -> Value {
    json!({
        "data": [{
            "id": entry.track_id.to_string(),
            "type": if entry.is_video { "videos" } else { "tracks" },
            "meta": { "itemId": entry.item_id },
        }]
    })
}

impl TidalClient {
    pub async fn get_playlist_items_page(
        &self,
        playlist_id: &str,
        offset: u32,
        limit: u32,
    ) -> Result<PlaylistItemsPage, SoneError> {
        let playlist_id = check_id(playlist_id)?;
        let response = self
            .execute(|client| {
                client
                    .get(format!(
                        "{}/playlists/{playlist_id}/items",
                        self.base_urls.api_v1
                    ))
                    .query(&[
                        ("countryCode", self.country_code()),
                        ("offset", offset.to_string()),
                        ("limit", limit.to_string()),
                    ])
            })
            .await?;
        let etag = read_etag(&response);
        let body = check_status(response).await?;

        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct ItemsBody {
            items: Vec<Value>,
            total_number_of_items: u32,
        }
        let body: ItemsBody = serde_json::from_str(&body)?;
        Ok(PlaylistItemsPage {
            items: parse_playlist_items(body.items)?,
            total_number_of_items: body.total_number_of_items,
            etag,
        })
    }

    pub async fn get_playlist_etag(&self, playlist_id: &str) -> Result<String, SoneError> {
        let playlist_id = check_id(playlist_id)?;
        let response = self
            .execute(|client| {
                client
                    .get(format!("{}/playlists/{playlist_id}", self.base_urls.api_v1))
                    .query(&[("countryCode", self.country_code())])
            })
            .await?;
        let etag = read_etag(&response);
        check_status(response).await?;
        Ok(etag.unwrap_or_else(|| "*".into()))
    }

    pub async fn remove_playlist_entry(
        &self,
        playlist_id: &str,
        entry: &PlaylistEntryRef,
    ) -> Result<(), SoneError> {
        let playlist_id = check_id(playlist_id)?;
        let url = format!(
            "{}/playlists/{playlist_id}/relationships/items",
            self.base_urls.openapi
        );
        let country_code = self.country_code();
        let body = build_removal_body(entry).to_string();
        let response = self
            .execute(|client| {
                client
                    .delete(&url)
                    .header("Content-Type", "application/vnd.api+json")
                    .query(&[("countryCode", country_code.as_str())])
                    .body(body.clone())
            })
            .await?;
        check_status(response).await.map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use fake_tidal::FakeTidal;
    use sone_core::SoneError;

    use super::super::test_support::connect;
    use super::super::{OnDupes, TidalTrack};

    async fn read_entries(client: &super::super::TidalClient) -> Vec<TidalTrack> {
        client
            .get_playlist_items_page("p1", 0, 100)
            .await
            .unwrap()
            .items
    }

    #[tokio::test]
    async fn the_chosen_entry_is_removed_behind_an_unavailable_track() {
        let server = FakeTidal::start().await;
        server.state().add_playlist("p1", "Road", &[10, 11, 20, 30]);
        server.state().unavailable_track_ids = vec![11];
        let client = connect(&server, "token-0");

        let entries = read_entries(&client).await;
        let chosen = entries.iter().find(|track| track.id == 20).unwrap();
        client
            .remove_playlist_entry("p1", &chosen.to_entry_ref().unwrap())
            .await
            .unwrap();

        assert_eq!(server.state().playlists["p1"].items, vec![10, 11, 30]);
    }

    #[tokio::test]
    async fn only_the_chosen_copy_of_a_repeated_track_is_removed() {
        let server = FakeTidal::start().await;
        server.state().add_playlist("p1", "Road", &[20, 10, 20]);
        let client = connect(&server, "token-0");

        let entries = read_entries(&client).await;
        client
            .remove_playlist_entry("p1", &entries[2].to_entry_ref().unwrap())
            .await
            .unwrap();

        assert_eq!(server.state().playlists["p1"].items, vec![20, 10]);
    }

    #[tokio::test]
    async fn an_entry_without_an_id_is_refused_before_any_request() {
        let server = FakeTidal::start().await;
        server.state().add_playlist("p1", "Road", &[10, 20]);
        let client = connect(&server, "token-0");

        let mut entries = read_entries(&client).await;
        entries[1].item_uuid = None;
        let refusal = entries[1].to_entry_ref().unwrap_err();

        assert!(matches!(refusal, SoneError::InvalidId));
        assert!(server.requests_to("DELETE", "/playlists").is_empty());
        assert_eq!(server.state().playlists["p1"].items, vec![10, 20]);
    }

    #[tokio::test]
    async fn a_removal_names_the_entry_in_a_json_api_body() {
        let server = FakeTidal::start().await;
        server.state().add_playlist("p1", "Road", &[10, 20]);
        server.state().video_ids = vec![20];
        let client = connect(&server, "token-0");

        let entries = read_entries(&client).await;
        client
            .remove_playlist_entry("p1", &entries[1].to_entry_ref().unwrap())
            .await
            .unwrap();

        let requests = server.requests_to("DELETE", "/playlists/p1/relationships/items");
        let body: serde_json::Value = serde_json::from_str(&requests[0].body).unwrap();
        assert_eq!(
            body,
            serde_json::json!({ "data": [{
                "id": "20",
                "type": "videos",
                "meta": { "itemId": "entry-20-0" },
            }] })
        );
    }

    #[tokio::test]
    async fn a_whole_playlist_is_read_by_window_past_an_empty_one() {
        let server = FakeTidal::start().await;
        let items: Vec<u64> = (1..=250).collect();
        server.state().add_playlist("p1", "Road", &items);
        server.state().unavailable_track_ids = [3].into_iter().chain(101..=200).collect();
        let client = connect(&server, "token-0");

        let tracks = client.get_playlist_tracks("p1").await.unwrap();

        let expected_ids: Vec<u64> = (1..=250)
            .filter(|id| *id != 3 && !(101..=200).contains(id))
            .collect();
        assert_eq!(
            tracks.iter().map(|track| track.id).collect::<Vec<_>>(),
            expected_ids
        );
        let offsets = server.requested_offsets("/playlists/p1/items");
        assert_eq!(offsets, ["0", "100", "200"]);
    }

    #[tokio::test]
    async fn tracks_are_added_under_the_current_etag() {
        let server = FakeTidal::start().await;
        server.state().add_playlist("p1", "Road", &[10]);
        let client = connect(&server, "token-0");

        let added_ids = client
            .add_tracks_to_playlist("p1", &[10, 20], OnDupes::Skip)
            .await
            .unwrap();

        assert_eq!(added_ids, vec![20]);
        assert_eq!(server.state().playlists["p1"].items, vec![10, 20]);
    }
}
