use gpui_kit::App;
use sone_services::lyrics::{Lyrics, LyricsChain, LyricsQuality, LyricsSources, TrackQuery};
use sone_store::LibraryStore;
use tidal_client::tidal_api::TidalTrack;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

use super::stored::read_stored;
use crate::backend::AppState;
use crate::settings::AppSettings;

pub fn read_sources(cx: &App) -> LyricsSources {
    let Some(settings) = AppSettings::try_global(cx) else {
        return LyricsSources::default();
    };
    let settings = settings.read(cx).get();
    LyricsSources {
        uses_extras: settings.extra_lyrics_sources,
        uses_unofficial: settings.unofficial_lyrics_sources,
    }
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
    let lyrics = AppState::global(cx)
        .lyrics
        .read_cached(track_id, read_sources(cx))?;
    (!lyrics.is_empty()).then_some(lyrics)
}

#[derive(Debug, PartialEq)]
pub enum LyricsUpdate {
    Found(Lyrics),
    Failed,
}

pub fn request_lyrics(track: &TidalTrack, cx: &App) -> UnboundedReceiver<LyricsUpdate> {
    let (sender, receiver) = unbounded_channel();
    let state = AppState::global(cx);
    let chain = state.lyrics.clone();
    let store = state.collection.store().clone();
    let (query, sources) = (make_query(track), read_sources(cx));
    drop(state.spawn_detached(async move {
        find_lyrics(&store, &chain, &query, sources, &sender).await
    }));
    receiver
}

async fn find_lyrics(
    store: &LibraryStore,
    chain: &LyricsChain,
    query: &TrackQuery,
    sources: LyricsSources,
    sender: &UnboundedSender<LyricsUpdate>,
) {
    let stored = store
        .offline_lyrics(query.track_id)
        .ok()
        .flatten()
        .filter(|stored| stored.is_usable_with(sources.mask()))
        .map(read_stored);
    let floor = stored.as_ref().and_then(Lyrics::quality);
    if let Some(stored) = stored {
        let _ = sender.send(LyricsUpdate::Found(stored));
    }
    if floor == Some(LyricsQuality::Word) {
        return;
    }
    let outcome = chain
        .fetch(query, sources, |lyrics| {
            if lyrics.quality() > floor {
                let _ = sender.send(LyricsUpdate::Found(lyrics.clone()));
            }
        })
        .await;
    if !outcome.is_complete && outcome.lyrics.is_empty() && floor.is_none() {
        let _ = sender.send(LyricsUpdate::Failed);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::json;
    use sone_services::async_trait;
    use sone_services::lyrics::{
        Lyrics, LyricsChain, LyricsError, LyricsProvider, LyricsSources, ProviderGroup, TrackQuery,
    };
    use sone_store::{LibraryStore, ListedTrack, OfflineCollection, StoredLyrics, TrackList};
    use tidal_client::tidal_api::TidalTrack;
    use tokio::sync::mpsc::unbounded_channel;

    use super::{find_lyrics, make_query, LyricsUpdate};
    use crate::lyrics::test_support::{FakeAnswerProvider, FakePlainProvider};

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

    fn make_store_with_stored_lyrics(stored: &StoredLyrics) -> LibraryStore {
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
        store.save_offline_lyrics(5, stored, 1).unwrap();
        store
    }

    fn make_stored_synced(group: ProviderGroup) -> StoredLyrics {
        StoredLyrics {
            provider: Some("LRCLIB".into()),
            synced_text: Some("[00:01.000] stored".into()),
            source_bit: group.bit(),
            asked_mask: 7,
            ..StoredLyrics::default()
        }
    }

    struct FakeFailingProvider;

    #[async_trait]
    impl LyricsProvider for FakeFailingProvider {
        fn name(&self) -> &str {
            "failing"
        }

        fn group(&self) -> ProviderGroup {
            ProviderGroup::Official
        }

        async fn fetch(&self, _: &TrackQuery) -> Result<Option<Lyrics>, LyricsError> {
            Err(LyricsError("offline".into()))
        }
    }

    async fn collect_updates(
        store: &LibraryStore,
        chain: &LyricsChain,
        sources: LyricsSources,
    ) -> Vec<LyricsUpdate> {
        let (sender, mut receiver) = unbounded_channel();
        let query = make_query(&make_track(json!({})));
        find_lyrics(store, chain, &query, sources, &sender).await;
        drop(sender);
        let mut updates = Vec::new();
        while let Some(update) = receiver.recv().await {
            updates.push(update);
        }
        updates
    }

    async fn collect(
        store: &LibraryStore,
        chain: &LyricsChain,
        sources: LyricsSources,
    ) -> Vec<Lyrics> {
        let updates = collect_updates(store, chain, sources).await;
        updates
            .into_iter()
            .filter_map(|update| match update {
                LyricsUpdate::Found(lyrics) => Some(lyrics),
                LyricsUpdate::Failed => None,
            })
            .collect()
    }

    fn all() -> LyricsSources {
        LyricsSources {
            uses_extras: true,
            uses_unofficial: true,
        }
    }

    #[tokio::test]
    async fn stored_lyrics_are_shown_when_every_provider_is_unreachable() {
        let store = make_store_with_stored_lyrics(&make_stored_synced(ProviderGroup::Extra));
        let chain = LyricsChain::new(vec![Arc::new(FakeFailingProvider)]);

        let updates = collect(&store, &chain, all()).await;

        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].provider.as_deref(), Some("LRCLIB"));
        assert_eq!(updates[0].lines[0].text, "stored");
    }

    #[tokio::test]
    async fn stored_lyrics_of_a_disabled_source_are_not_shown() {
        let store = make_store_with_stored_lyrics(&make_stored_synced(ProviderGroup::Extra));
        let chain = LyricsChain::new(vec![Arc::new(FakeFailingProvider)]);

        let updates = collect(&store, &chain, LyricsSources::default()).await;

        assert!(updates.is_empty());
    }

    #[tokio::test]
    async fn an_empty_stored_answer_does_not_hide_what_the_chain_finds() {
        let empty = StoredLyrics {
            asked_mask: 1,
            ..StoredLyrics::default()
        };
        let store = make_store_with_stored_lyrics(&empty);
        let chain = LyricsChain::new(vec![Arc::new(FakePlainProvider)]);

        let updates = collect(&store, &chain, all()).await;

        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].text.as_deref(), Some("words"));
    }

    #[tokio::test]
    async fn stored_plain_lyrics_are_replaced_by_a_better_answer_but_not_by_an_equal_one() {
        let plain = StoredLyrics {
            text: Some("old".into()),
            asked_mask: 1,
            ..StoredLyrics::default()
        };
        let store = make_store_with_stored_lyrics(&plain);
        let chain = LyricsChain::new(vec![Arc::new(FakePlainProvider)]);
        assert_eq!(collect(&store, &chain, all()).await.len(), 1);

        let synced = make_stored_synced(ProviderGroup::Official);
        let store = make_store_with_stored_lyrics(&synced);
        assert_eq!(collect(&store, &chain, all()).await.len(), 1);
    }

    #[tokio::test]
    async fn a_chain_that_fails_without_stored_lyrics_reports_the_failure() {
        let store = LibraryStore::open_in_memory().unwrap();
        let chain = LyricsChain::new(vec![Arc::new(FakeFailingProvider)]);

        let updates = collect_updates(&store, &chain, all()).await;

        assert_eq!(updates, [LyricsUpdate::Failed]);
    }

    #[tokio::test]
    async fn a_chain_that_fails_next_to_stored_lyrics_reports_no_failure() {
        let store = make_store_with_stored_lyrics(&make_stored_synced(ProviderGroup::Official));
        let chain = LyricsChain::new(vec![Arc::new(FakeFailingProvider)]);

        let updates = collect_updates(&store, &chain, all()).await;

        assert!(updates
            .iter()
            .all(|update| matches!(update, LyricsUpdate::Found(_))));
    }

    #[tokio::test]
    async fn a_definite_empty_answer_is_not_a_failure() {
        let store = LibraryStore::open_in_memory().unwrap();
        let empty = FakeAnswerProvider::new(ProviderGroup::Official, None);
        let chain = LyricsChain::new(vec![Arc::new(empty)]);

        let updates = collect_updates(&store, &chain, all()).await;

        assert!(updates.is_empty());
    }

    #[tokio::test]
    async fn lyrics_from_one_provider_hide_the_failure_of_another() {
        let store = LibraryStore::open_in_memory().unwrap();
        let chain = LyricsChain::new(vec![
            Arc::new(FakeFailingProvider),
            Arc::new(FakePlainProvider),
        ]);

        let updates = collect_updates(&store, &chain, all()).await;

        assert_eq!(updates.len(), 1);
        assert!(matches!(updates[0], LyricsUpdate::Found(_)));
    }
}
