use serde::Deserialize;
use serde_json::Value;
use sone_core::SoneError;

use super::check_id;
use super::conditional::read_etag;
use super::transport::check_status;
use super::{parse_playlist_items, TidalClient, TidalTrack};

#[derive(Debug, Clone)]
pub struct PlaylistItem {
    pub index: u32,
    pub track: TidalTrack,
}

#[derive(Debug, Clone)]
pub struct PlaylistItemsPage {
    pub items: Vec<PlaylistItem>,
    pub item_count: u32,
    pub total_number_of_items: u32,
    pub etag: Option<String>,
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
        let item_count = body.items.len() as u32;
        let mut items = Vec::with_capacity(body.items.len());
        for (index, entry) in (offset..).zip(body.items) {
            let tracks = parse_playlist_items(vec![entry])?;
            items.extend(
                tracks
                    .into_iter()
                    .map(|track| PlaylistItem { index, track }),
            );
        }
        Ok(PlaylistItemsPage {
            items,
            item_count,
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

    pub async fn remove_playlist_items(
        &self,
        playlist_id: &str,
        etag: &str,
        indices: &[u32],
    ) -> Result<(), SoneError> {
        let playlist_id = check_id(playlist_id)?;
        let indices = indices
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let response = self
            .execute(|client| {
                client
                    .delete(format!(
                        "{}/playlists/{playlist_id}/items/{indices}",
                        self.base_urls.api_v1
                    ))
                    .header("If-None-Match", etag)
                    .query(&[("countryCode", self.country_code())])
            })
            .await?;
        check_status(response).await.map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use fake_tidal::FakeTidal;
    use sone_core::ErrorKind;

    use super::super::test_support::connect;
    use super::super::OnDupes;

    #[tokio::test]
    async fn items_are_removed_under_the_etag_they_were_read_with() {
        let server = FakeTidal::start().await;
        server.state().add_playlist("p1", "Road", &[10, 20, 30]);
        let client = connect(&server, "token-0");

        let page = client.get_playlist_items_page("p1", 1, 2).await.unwrap();
        assert_eq!(
            page.items
                .iter()
                .map(|item| (item.index, item.track.id))
                .collect::<Vec<_>>(),
            vec![(1, 20), (2, 30)]
        );
        client
            .remove_playlist_items("p1", &page.etag.unwrap(), &[1])
            .await
            .unwrap();

        assert_eq!(server.state().playlists["p1"].items, vec![10, 30]);
    }

    #[tokio::test]
    async fn a_playlist_changed_elsewhere_surfaces_as_a_conflict() {
        let server = FakeTidal::start().await;
        server.state().add_playlist("p1", "Road", &[10, 20, 30]);
        let client = connect(&server, "token-0");
        let page = client.get_playlist_items_page("p1", 0, 100).await.unwrap();
        server
            .state()
            .edit_playlist("p1", |playlist| playlist.items.insert(0, 99));

        let error = client
            .remove_playlist_items("p1", &page.etag.unwrap(), &[1])
            .await
            .unwrap_err();

        assert_eq!(error.kind(), ErrorKind::Conflict);
        assert_eq!(server.state().playlists["p1"].items, vec![99, 10, 20, 30]);
        assert_eq!(server.requests_to("DELETE", "/playlists/p1").len(), 1);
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
