use serde_json::{json, Value};
use sone_core::SoneError;

use super::transport::check_status;
use super::{check_id, TidalClient};
use crate::save_for_later::{
    list_track_ids, merge_tracks_doc, parse_page, read_document, read_refs, SaveForLaterRef,
    SavedItemsPage, MAX_ID_PAGES, MAX_REFS_PER_REQUEST,
};

const PAGE_INCLUDES: &str =
    "items,items.artists,items.coverArt,items.thumbnailArt,items.profileArt";

fn parse_document(body: &str) -> Result<Value, SoneError> {
    Ok(serde_json::from_str(body)?)
}

fn build_mutation_body(refs: &[SaveForLaterRef]) -> Value {
    let data: Vec<Value> = refs
        .iter()
        .map(|reference| json!({ "type": reference.kind.as_str(), "id": reference.id }))
        .collect();
    json!({ "data": data })
}

impl TidalClient {
    fn build_save_for_later_url(&self) -> String {
        format!(
            "{}/userCollectionSaveForLaters/me/relationships/items",
            self.base_urls.openapi
        )
    }

    async fn get_save_for_later_document(
        &self,
        url: &str,
        query: &[(&str, &str)],
    ) -> Result<Value, SoneError> {
        let country_code = self.country_code();
        let response = self
            .execute(|client| {
                client
                    .get(url)
                    .query(&[("countryCode", country_code.as_str())])
                    .query(query)
            })
            .await?;
        parse_document(&check_status(response).await?)
    }

    pub async fn get_save_for_later_ids(&self) -> Result<Vec<SaveForLaterRef>, SoneError> {
        let url = self.build_save_for_later_url();
        let mut refs = Vec::new();
        let mut cursor: Option<String> = None;
        for _ in 0..MAX_ID_PAGES {
            let query: Vec<(&str, &str)> = cursor
                .as_deref()
                .map(|cursor| ("page[cursor]", cursor))
                .into_iter()
                .collect();
            let doc = self.get_save_for_later_document(&url, &query).await?;
            refs.extend(read_refs(&doc));
            cursor = crate::save_for_later::read_next_cursor(&doc);
            if cursor.is_none() {
                return Ok(refs);
            }
        }
        log::warn!(
            "[get_save_for_later_ids] stopped after {MAX_ID_PAGES} pages with {} ids",
            refs.len()
        );
        Ok(refs)
    }

    pub async fn get_save_for_later_page(
        &self,
        cursor: Option<&str>,
    ) -> Result<SavedItemsPage, SoneError> {
        let url = self.build_save_for_later_url();
        let mut query = vec![("include", PAGE_INCLUDES)];
        query.extend(cursor.map(|cursor| ("page[cursor]", cursor)));
        let doc = self.get_save_for_later_document(&url, &query).await?;
        let mut page = read_document(doc);

        let tracks_url = format!("{}/tracks", self.base_urls.openapi);
        for chunk in list_track_ids(&page).chunks(MAX_REFS_PER_REQUEST) {
            let mut query = vec![("include", "albums.coverArt")];
            query.extend(chunk.iter().map(|id| ("filter[id]", id.as_str())));
            match self.get_save_for_later_document(&tracks_url, &query).await {
                Ok(tracks_doc) => merge_tracks_doc(&mut page, tracks_doc),
                Err(error) => {
                    log::warn!("[get_save_for_later_page] track albums failed: {error}")
                }
            }
        }
        Ok(parse_page(page))
    }

    pub async fn add_to_save_for_later(&self, refs: &[SaveForLaterRef]) -> Result<(), SoneError> {
        self.mutate_save_for_later(reqwest::Method::POST, refs)
            .await
    }

    pub async fn remove_from_save_for_later(
        &self,
        refs: &[SaveForLaterRef],
    ) -> Result<(), SoneError> {
        self.mutate_save_for_later(reqwest::Method::DELETE, refs)
            .await
    }

    async fn mutate_save_for_later(
        &self,
        method: reqwest::Method,
        refs: &[SaveForLaterRef],
    ) -> Result<(), SoneError> {
        for reference in refs {
            check_id(&reference.id)?;
        }
        let url = self.build_save_for_later_url();
        let country_code = self.country_code();
        for chunk in refs.chunks(MAX_REFS_PER_REQUEST) {
            let body = build_mutation_body(chunk).to_string();
            let response = self
                .execute(|client| {
                    client
                        .request(method.clone(), &url)
                        .header("Content-Type", "application/vnd.api+json")
                        .query(&[("countryCode", country_code.as_str())])
                        .body(body.clone())
                })
                .await?;
            check_status(response).await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use fake_tidal::FakeTidal;
    use sone_core::SoneError;

    use super::super::test_support::connect;
    use crate::save_for_later::{SaveForLaterRef, SaveForLaterType, SavedKind};

    fn make_track_ref(id: u64) -> SaveForLaterRef {
        SaveForLaterRef::new(SaveForLaterType::Track, id)
    }

    #[tokio::test]
    async fn saved_items_are_added_listed_and_removed() {
        let server = FakeTidal::start().await;
        let client = connect(&server, "token-0");
        let album = SaveForLaterRef::new(SaveForLaterType::Album, 7);

        client
            .add_to_save_for_later(&[make_track_ref(1), album.clone()])
            .await
            .unwrap();
        assert!(server.state().is_saved_for_later("albums", 7));
        assert_eq!(
            client.get_save_for_later_ids().await.unwrap(),
            vec![album.clone(), make_track_ref(1)]
        );

        client.remove_from_save_for_later(&[album]).await.unwrap();
        assert!(!server.state().is_saved_for_later("albums", 7));
        assert!(server.state().is_saved_for_later("tracks", 1));
    }

    #[tokio::test]
    async fn changes_are_sent_in_requests_of_twenty() {
        let server = FakeTidal::start().await;
        let client = connect(&server, "token-0");
        let refs: Vec<SaveForLaterRef> = (1..=45).map(make_track_ref).collect();

        client.add_to_save_for_later(&refs).await.unwrap();

        let sizes: Vec<usize> = server
            .requests_to("POST", "userCollectionSaveForLaters")
            .iter()
            .map(|request| {
                let body: serde_json::Value = serde_json::from_str(&request.body).unwrap();
                body["data"].as_array().unwrap().len()
            })
            .collect();
        assert_eq!(sizes, vec![20, 20, 5]);
        assert_eq!(server.state().saved.len(), 45);
    }

    #[tokio::test]
    async fn an_id_that_could_leave_the_path_is_refused_before_any_request() {
        let server = FakeTidal::start().await;
        let client = connect(&server, "token-0");
        let bad = SaveForLaterRef::new(SaveForLaterType::Playlist, "a/b");

        let error = client.add_to_save_for_later(&[bad]).await.unwrap_err();

        assert!(matches!(error, SoneError::InvalidId));
        assert!(server.requests().is_empty());
    }

    #[tokio::test]
    async fn ids_are_read_across_every_page() {
        let server = FakeTidal::start().await;
        {
            let mut state = server.state();
            state.saved_page_size = 2;
            for id in 1..=5 {
                state.save_for_later("tracks", id);
            }
        }
        let client = connect(&server, "token-0");

        let ids = client.get_save_for_later_ids().await.unwrap();

        assert_eq!(ids, (1..=5).rev().map(make_track_ref).collect::<Vec<_>>());
        assert_eq!(
            server
                .requests_to("GET", "userCollectionSaveForLaters")
                .len(),
            3
        );
    }

    #[tokio::test]
    async fn a_page_carries_cards_with_track_covers_and_a_cursor_to_the_next() {
        let server = FakeTidal::start().await;
        {
            let mut state = server.state();
            state.saved_page_size = 2;
            state.save_for_later("albums", 10);
            state.save_for_later("tracks", 21);
            state.save_for_later("playlists", "mix-1");
        }
        let client = connect(&server, "token-0");

        let first = client.get_save_for_later_page(None).await.unwrap();
        let kinds: Vec<SavedKind> = first.items.iter().map(|item| item.kind).collect();
        assert_eq!(kinds, vec![SavedKind::Mix, SavedKind::Track]);
        assert!(first.items[1].raw["album"]["cover"].is_string());
        assert_eq!(first.items[1].raw["artists"][0]["name"], "Artist");
        assert_eq!(first.next_cursor.as_deref(), Some("2"));

        let second = client
            .get_save_for_later_page(first.next_cursor.as_deref())
            .await
            .unwrap();
        assert_eq!(second.items.len(), 1);
        assert_eq!(second.items[0].raw["title"], "Album 10");
        assert_eq!(second.next_cursor, None);
    }

    #[tokio::test]
    async fn a_page_survives_the_track_album_lookup_failing() {
        let server = FakeTidal::start().await;
        server.state().save_for_later("tracks", 21);
        let client = connect(&server, "token-0");
        server.fail_every(
            "GET",
            "/openapi/tracks",
            fake_tidal::Fault::Status(500, "{}".into()),
        );

        let page = client.get_save_for_later_page(None).await.unwrap();

        assert_eq!(page.items.len(), 1);
        assert!(page.items[0].raw.get("album").is_none());
    }
}
