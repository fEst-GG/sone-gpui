use std::future::Future;

use gpui_kit::App;
use sone_services::lyrics::{Lyrics, LyricsChain, LyricsError, TrackQuery};
use sone_store::LibraryStore;
use tidal_client::tidal_api::TidalTrack;

use super::stored::read_stored;
use crate::backend::AppState;
use crate::settings::AppSettings;

pub(super) fn uses_extras(cx: &App) -> bool {
    AppSettings::try_global(cx).is_none_or(|settings| settings.read(cx).get().extra_lyrics_sources)
}

pub fn make_query(track: &TidalTrack) -> TrackQuery {
    let artist = track
        .artist
        .as_ref()
        .or_else(|| track.artists.as_ref().and_then(|artists| artists.first()))
        .map(|artist| artist.name.clone())
        .unwrap_or_default();
    TrackQuery {
        track_id: track.id,
        title: track.title.clone(),
        artist,
        album: track.album.as_ref().map(|album| album.title.clone()),
        duration_secs: track.duration,
        isrc: track.isrc.clone(),
    }
}

pub fn read_cached_lyrics(track_id: u64, cx: &App) -> Option<Lyrics> {
    AppState::global(cx)
        .lyrics
        .read_cached(track_id, uses_extras(cx))
}

pub fn request_lyrics(
    track: &TidalTrack,
    cx: &App,
) -> impl Future<Output = Result<Result<Lyrics, LyricsError>, String>> {
    let state = AppState::global(cx);
    let chain = state.lyrics.clone();
    let store = state.collection.store().clone();
    let (query, uses_extras) = (make_query(track), uses_extras(cx));
    state.spawn(async move { find_lyrics(&store, &chain, &query, uses_extras).await })
}

async fn find_lyrics(
    store: &LibraryStore,
    chain: &LyricsChain,
    query: &TrackQuery,
    uses_extras: bool,
) -> Result<Lyrics, LyricsError> {
    let stored = store.offline_lyrics(query.track_id).ok().flatten();
    if let Some(stored) = stored.filter(|stored| !stored.is_empty()) {
        return Ok(read_stored(stored));
    }
    chain.fetch(query, uses_extras).await
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::json;
    use sone_services::async_trait;
    use sone_services::lyrics::{Lyrics, LyricsChain, LyricsError, LyricsProvider, TrackQuery};
    use sone_store::{LibraryStore, ListedTrack, OfflineCollection, StoredLyrics, TrackList};
    use tidal_client::tidal_api::TidalTrack;

    use super::{find_lyrics, make_query};

    fn make_track(extra: serde_json::Value) -> TidalTrack {
        let mut value = json!({"id": 5, "title": "Song", "duration": 200});
        value
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn the_query_takes_the_main_artist_album_duration_and_isrc() {
        let track = make_track(json!({
            "artist": {"id": 1, "name": "Main"},
            "artists": [{"id": 2, "name": "Other"}],
            "album": {"id": 3, "title": "Album"},
            "isrc": "USUG12408493",
        }));
        let query = make_query(&track);
        assert_eq!(
            (query.track_id, query.title.as_str(), query.artist.as_str()),
            (5, "Song", "Main")
        );
        assert_eq!(query.album.as_deref(), Some("Album"));
        assert_eq!(query.duration_secs, 200);
        assert_eq!(query.isrc.as_deref(), Some("USUG12408493"));
    }

    #[test]
    fn without_a_main_artist_the_first_listed_one_is_used() {
        let track = make_track(json!({"artists": [{"id": 2, "name": "Other"}]}));
        assert_eq!(make_query(&track).artist, "Other");
        assert_eq!(make_query(&make_track(json!({}))).artist, "");
    }

    fn make_store_with_stored_lyrics() -> LibraryStore {
        let store = LibraryStore::open_in_memory().unwrap();
        let collection = OfflineCollection::Album(7);
        store.enable_offline(&collection, 1).unwrap();
        let list = TrackList {
            header: json!({}),
            tracks: vec![ListedTrack {
                position: 0,
                track_id: 5,
                is_video: false,
                item: json!({ "id": 5 }),
            }],
            revision: None,
        };
        store.replace_track_list(&collection, &list, 1).unwrap();
        store.reconcile_offline_tracks(true, 1).unwrap();
        let stored = StoredLyrics {
            provider: Some("LRCLIB".into()),
            synced_text: Some("[00:01.000] stored".into()),
            ..StoredLyrics::default()
        };
        store.save_offline_lyrics(5, &stored, 1).unwrap();
        store
    }

    struct FakeFailingProvider;

    #[async_trait]
    impl LyricsProvider for FakeFailingProvider {
        fn name(&self) -> &str {
            "failing"
        }

        async fn fetch(&self, _: &TrackQuery) -> Result<Option<Lyrics>, LyricsError> {
            Err(LyricsError("offline".into()))
        }
    }

    #[tokio::test]
    async fn stored_lyrics_are_shown_when_every_provider_is_unreachable() {
        let store = make_store_with_stored_lyrics();
        let chain = LyricsChain::new(Arc::new(FakeFailingProvider), Vec::new());
        let track = make_track(json!({}));

        let lyrics = find_lyrics(&store, &chain, &make_query(&track), true)
            .await
            .unwrap();

        assert_eq!(lyrics.provider.as_deref(), Some("LRCLIB"));
        assert_eq!(lyrics.lines[0].text, "stored");
    }

    #[tokio::test]
    async fn without_stored_lyrics_the_chain_decides_and_empty_stored_lyrics_do_not_count() {
        let store = make_store_with_stored_lyrics();
        store
            .save_offline_lyrics(5, &StoredLyrics::default(), 2)
            .unwrap();
        let chain = LyricsChain::new(Arc::new(FakeFailingProvider), Vec::new());
        let track = make_track(json!({}));

        let result = find_lyrics(&store, &chain, &make_query(&track), true).await;

        assert_eq!(result, Err(LyricsError("offline".into())));
    }
}
