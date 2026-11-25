use gpui_kit::{point, px, Modifiers, MouseButton, MouseDownEvent, TestAppContext};
use serde_json::json;
use sone_store::Favorite;
use tidal_client::tidal_api::FavoriteKind;

use super::{click, mark_synced, open_view, redraw, settle};
use crate::collection::test_support::open_library;
use crate::playback::ContentPrefs;
use crate::toast::{ToastKind, Toaster};

fn store_flagged_tracks(store: &sone_store::LibraryStore) {
    let favorites: Vec<Favorite> = [(1, "2026-01-03", false), (2, "2026-01-02", true)]
        .iter()
        .map(|(id, added_at, is_explicit)| Favorite {
            id: id.to_string(),
            added_at: added_at.to_string(),
            item: json!({
                "id": id,
                "title": "Song",
                "duration": 180,
                "explicit": is_explicit,
                "artist": { "id": 1, "name": "Artist" },
            }),
        })
        .collect();
    store
        .upsert_favorites(FavoriteKind::Track, &favorites)
        .unwrap();
}

#[gpui_kit::test]
fn a_blocked_row_neither_plays_nor_opens_a_menu(cx: &mut TestAppContext) {
    open_library(cx, store_flagged_tracks);
    mark_synced(cx);
    let (view, cx) = open_view(cx);
    let player = view.read_with(cx, |view, _| view.player.clone());
    player.update(cx, |player, cx| {
        player.set_content_prefs(
            ContentPrefs {
                allow_explicit: false,
                allow_ai: true,
            },
            cx,
        )
    });
    settle(cx);

    click(cx, "track-row-4");
    let blocked_row = cx.debug_bounds("track-row-4").unwrap();
    cx.simulate_event(MouseDownEvent {
        position: blocked_row.center(),
        button: MouseButton::Right,
        click_count: 1,
        ..Default::default()
    });
    settle(cx);

    assert!(player.read_with(cx, |player, _| player.current_track().is_none()));
    assert!(cx.update(|_, cx| Toaster::global(cx).read(cx).messages().is_empty()));
    assert!(cx.debug_bounds("context-menu").is_none());
    redraw(cx);
    assert!(cx.debug_bounds("anchor-track-more-4").is_none());
    assert!(cx.debug_bounds("anchor-track-more-3").is_some());

    let row = cx.debug_bounds("track-row-3").unwrap();
    cx.simulate_click(row.origin + point(px(120.), px(30.)), Modifiers::default());
    settle(cx);
    assert_eq!(
        cx.update(|_, cx| Toaster::global(cx).read(cx).messages()),
        [(ToastKind::Error, "Playback failed".to_string())]
    );
}
