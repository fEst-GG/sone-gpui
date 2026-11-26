use gpui_kit::{
    point, px, AppContext, Entity, Modifiers, ScrollHandle, TestAppContext, VisualTestContext,
};
use serde_json::json;
use sone_store::Favorite;
use sone_sync::{SyncMode, SyncScope};
use tidal_client::tidal_api::FavoriteKind;

use super::{Feed, Home, HomeFeedCache};
use crate::backend::AppState;
use crate::collection::test_support::{connect_library, wait_until};
use crate::collection::Library;
use crate::pages::test_support::{click, collect_views, open_page, open_player, read_bounds};
use crate::pages::PageScroll;
use crate::playback::Player;

fn open_home(
    cx: &mut TestAppContext,
    player: Entity<Player>,
) -> (Entity<Home>, &mut VisualTestContext) {
    let section = json!({
        "sectionType": "SHORTCUT_LIST",
        "items": [{ "uuid": "p", "type": "PLAYLIST", "title": "Road" }],
    });
    cx.update(|cx| {
        let mut cache = HomeFeedCache::default();
        cache.feeds.insert(
            "static".into(),
            Feed {
                sections: vec![section.to_string().into()],
                ..Default::default()
            },
        );
        cx.set_global(cache);
    });
    let home = cx.new(|cx| Home::new(player, PageScroll(ScrollHandle::new()), cx));
    let cx = open_page(cx, home.clone().into());
    (home, cx)
}

fn read_playback(
    player: &Entity<Player>,
    cx: &mut VisualTestContext,
) -> (Option<u64>, Option<(String, String)>) {
    player.read_with(cx, |player, _| {
        let source = player
            .source()
            .map(|source| (source.kind.clone(), source.id.clone()));
        (player.model().current_track().map(|track| track.id), source)
    })
}

#[gpui_kit::test]
fn a_click_on_a_shortcut_cover_plays_it_without_opening_it(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().add_playlist("p", "Road", &[1, 2, 3]);
    let _held_stream = server.hold_next("GET", "playbackinfo");
    let player = open_player(cx);
    let (home, cx) = open_home(cx, player.clone());
    let views = collect_views(&home, cx);

    click(cx, "shortcut-cover-0");
    wait_until(cx, |cx| read_playback(&player, cx).0.is_some());

    assert_eq!(
        read_playback(&player, cx),
        (Some(1), Some(("playlist".into(), "p".into())))
    );
    assert!(views.borrow().is_empty());
}

#[gpui_kit::test]
fn a_click_on_a_shortcut_title_opens_it_without_playing(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let (home, cx) = open_home(cx, player.clone());
    let views = collect_views(&home, cx);
    let cover = read_bounds(cx, "shortcut-cover-0");

    cx.simulate_click(
        cover.center() + point(cover.size.width, px(0.)),
        Modifiers::default(),
    );

    assert_eq!(views.borrow().len(), 1);
    assert_eq!(read_playback(&player, cx), (None, None));
}

#[gpui_kit::test]
fn a_click_on_the_loved_tracks_cover_plays_the_loved_tracks(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    for id in [1, 2] {
        server.state().like("tracks", id);
    }
    cx.update(|cx| {
        let collection = AppState::global(cx).collection.clone();
        AppState::global(cx)
            .block_on(async move { collection.sync(SyncMode::Delta, SyncScope::All).await })
            .unwrap();
    });
    cx.run_until_parked();
    let rows: Vec<Favorite> = [(1, "Beta", "2026-01-01"), (2, "Alpha", "2026-01-03")]
        .into_iter()
        .map(|(id, title, added_at)| Favorite {
            id: id.to_string(),
            added_at: added_at.to_string(),
            item: json!({
                "id": id,
                "title": title,
                "duration": 180,
                "artist": { "id": 1, "name": "Artist" },
            }),
        })
        .collect();
    cx.update(|cx| {
        Library::global(cx).update(cx, |library, cx| {
            let store = library.collection().store();
            store.upsert_favorites(FavoriteKind::Track, &rows).unwrap();
            library.restore(cx);
        })
    });
    cx.run_until_parked();
    let _held_stream = server.hold_next("GET", "playbackinfo");
    let player = open_player(cx);
    let (home, cx) = open_home(cx, player.clone());
    let views = collect_views(&home, cx);

    click(cx, "shortcut-cover-loved");
    wait_until(cx, |cx| read_playback(&player, cx).0.is_some());

    assert_eq!(
        read_playback(&player, cx),
        (Some(2), Some(("favorites".into(), "favorites".into())))
    );
    assert_eq!(player.read_with(cx, |player, _| player.queue_len()), 2);
    assert!(views.borrow().is_empty());
}
