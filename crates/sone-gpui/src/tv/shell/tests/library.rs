use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use serde_json::json;
use sone_store::Favorite;
use tidal_client::tidal_api::FavoriteKind;

use super::{open_tv, press, read_focus, serve_album_tracks, wait_for};
use crate::collection::Library;
use crate::pages::CurrentUser;
use crate::tv::feed::TvFeed;
use crate::tv::profile::TvProfile;
use crate::tv::TvShell;

fn store_favorite_album(cx: &mut VisualTestContext) {
    store_favorite_albums(1..2, cx);
}

fn store_favorite_albums(ids: std::ops::Range<u64>, cx: &mut VisualTestContext) {
    let albums: Vec<Favorite> = ids
        .map(|id| Favorite {
            id: id.to_string(),
            added_at: "2026-01-01".into(),
            item: json!({ "id": id, "title": format!("Album {id}") }),
        })
        .collect();
    cx.update(|_, cx| {
        Library::global(cx).update(cx, |library, cx| {
            let store = library.collection().store();
            store
                .upsert_favorites(FavoriteKind::Album, &albums)
                .unwrap();
            library.restore(cx);
        })
    });
    cx.run_until_parked();
}

fn find_screen<V: 'static>(shell: &Entity<TvShell>, cx: &mut VisualTestContext) -> Entity<V> {
    shell.read_with(cx, |shell, _| {
        let screen = shell.stack.last().unwrap().screen.clone();
        screen.downcast::<V>().unwrap()
    })
}

#[gpui_kit::test]
fn the_feed_lists_updates_that_open_and_marks_them_seen(cx: &mut TestAppContext) {
    let server = serve_album_tracks(cx);
    cx.update(|cx| cx.set_global(CurrentUser(Some(1))));
    let (shell, _, cx) = open_tv(cx, vec![]);
    press(cx, "left down down enter");
    wait_for(cx, "tv-retry");

    let feed = json!({ "items": [{
        "kind": "album",
        "occurredAt": "2020-01-01T00:00:00Z",
        "item": { "id": 1, "title": "Album 1" },
    }] });
    find_screen::<TvFeed>(&shell, cx).update(cx, |screen, cx| screen.apply(Ok(feed), cx));
    wait_for(cx, "tv-feed-0-0");
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-feed-0-0"));
    press(cx, "enter");
    wait_for(cx, "tv-track-2");
    press(cx, "escape");

    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-feed-0-0"));
    assert!(!server.requests_to("PUT", "feed/activities/seen").is_empty());
}

#[gpui_kit::test]
fn the_library_shows_stored_favorites_that_open(cx: &mut TestAppContext) {
    let _server = serve_album_tracks(cx);
    let (shell, _, cx) = open_tv(cx, vec![]);
    press(cx, "left down down down enter");
    wait_for(cx, "tv-collection-loved");
    assert!(cx.debug_bounds("tv-collection-albums-0").is_none());

    store_favorite_album(cx);
    wait_for(cx, "tv-collection-albums-0");
    assert_eq!(
        read_focus(&shell, cx).as_deref(),
        Some("tv-collection-loved")
    );
    press(cx, "down enter");

    wait_for(cx, "tv-track-2");
}

#[gpui_kit::test]
fn the_profile_lists_public_playlists_that_open(cx: &mut TestAppContext) {
    let server = serve_album_tracks(cx);
    server.state().add_playlist("u1", "Mine", &[1, 2]);
    cx.update(|cx| cx.set_global(CurrentUser(Some(1))));
    let (shell, _, cx) = open_tv(cx, vec![]);
    press(cx, "left down down down enter");
    wait_for(cx, "tv-collection-profile");

    press(cx, "right enter");
    wait_for(cx, "tv-retry");
    let profile = json!({
        "name": "Fest",
        "handle": "fest",
        "publicPlaylists": [{ "id": "u1", "title": "Mine", "numberOfTracks": 2 }],
    });
    find_screen::<TvProfile>(&shell, cx).update(cx, |screen, cx| screen.apply(Ok(profile), cx));
    wait_for(cx, "tv-profile-playlists-0");
    press(cx, "enter");

    wait_for(cx, "tv-track-1");
}

#[gpui_kit::test]
fn a_library_change_keeps_the_rows_where_they_were(cx: &mut TestAppContext) {
    let _server = serve_album_tracks(cx);
    let (shell, _, cx) = open_tv(cx, vec![]);
    store_favorite_albums(1..13, cx);
    press(cx, "left down down down enter");
    wait_for(cx, "tv-collection-albums-0");
    press(cx, &format!("down {}", ["right"; 9].join(" ")));
    assert_eq!(
        read_focus(&shell, cx).as_deref(),
        Some("tv-collection-albums-9")
    );
    let initial_bounds = cx.debug_bounds("tv-collection-albums-9").unwrap();

    cx.update(|_, cx| Library::global(cx).update(cx, |_, cx| cx.notify()));
    press(cx, "");

    assert_eq!(
        cx.debug_bounds("tv-collection-albums-9"),
        Some(initial_bounds)
    );
}

#[gpui_kit::test]
fn an_empty_library_says_so_once_synced(cx: &mut TestAppContext) {
    let (_, _, cx) = open_tv(cx, vec![]);
    press(cx, "left down down down enter");
    wait_for(cx, "tv-collection-loved");
    assert!(cx.debug_bounds("tv-empty").is_none());

    cx.update(|_, cx| Library::global(cx).update(cx, |library, cx| library.mark_synced(cx)));

    wait_for(cx, "tv-empty");
}

#[gpui_kit::test]
fn a_profile_without_public_playlists_says_so(cx: &mut TestAppContext) {
    let _server = serve_album_tracks(cx);
    cx.update(|cx| cx.set_global(CurrentUser(Some(1))));
    let (shell, _, cx) = open_tv(cx, vec![]);
    press(cx, "left down down down enter");
    wait_for(cx, "tv-collection-profile");
    press(cx, "right enter");
    wait_for(cx, "tv-retry");

    let profile = json!({ "name": "Fest", "publicPlaylists": [] });
    find_screen::<TvProfile>(&shell, cx).update(cx, |screen, cx| screen.apply(Ok(profile), cx));

    wait_for(cx, "tv-empty");
}
