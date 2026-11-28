use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{TestAppContext, VisualTestContext};
use sone_services::lyrics::{Lyrics, ProviderGroup};

use super::setter_tests::open_with;
use crate::backend::AppState;
use crate::collection::test_support::wait_until;
use crate::lyrics::start_offline_lyrics_sync;
use crate::lyrics::test_support::{make_ready_track, seed_providers, FakeAnswerProvider};

fn advance_time(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_secs(1));
}

#[gpui_kit::test]
fn turning_a_lyrics_source_on_asks_it_for_the_downloaded_tracks_at_once(cx: &mut TestAppContext) {
    let (fixture, cx) = open_with(cx, |settings| {
        settings.extra_lyrics_sources = false;
        settings.unofficial_lyrics_sources = false;
    });
    let store = cx.update(|_, cx| AppState::global(cx).collection.store().clone());
    make_ready_track(&store, 5);
    let words = Lyrics {
        text: Some("words".into()),
        ..Lyrics::default()
    };
    cx.update(|_, cx| {
        seed_providers(
            vec![
                Arc::new(FakeAnswerProvider::new(ProviderGroup::Official, None)),
                Arc::new(FakeAnswerProvider::new(
                    ProviderGroup::Extra,
                    Some(words.clone()),
                )),
                Arc::new(FakeAnswerProvider::new(
                    ProviderGroup::Unofficial,
                    Some(words),
                )),
            ],
            cx,
        );
        start_offline_lyrics_sync(cx);
    });
    wait_until(cx, |cx| {
        advance_time(cx);
        store.offline_lyrics(5).unwrap().is_some()
    });
    assert!(store.offline_lyrics(5).unwrap().unwrap().is_empty());

    fixture.settings.update(cx, |settings, cx| {
        settings.set_extra_lyrics_sources(true, cx)
    });
    wait_until(cx, |cx| {
        advance_time(cx);
        store
            .offline_lyrics(5)
            .unwrap()
            .is_some_and(|row| !row.is_empty())
    });
    assert_eq!(store.offline_lyrics(5).unwrap().unwrap().source_bit, 2);

    fixture.settings.update(cx, |settings, cx| {
        settings.set_extra_lyrics_sources(false, cx);
        settings.set_unofficial_lyrics_sources(true, cx);
    });
    wait_until(cx, |cx| {
        advance_time(cx);
        store
            .offline_lyrics(5)
            .unwrap()
            .is_some_and(|row| row.source_bit == 4)
    });
}
