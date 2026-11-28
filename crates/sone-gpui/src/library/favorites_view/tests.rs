mod content;
mod header;
mod sticky;
mod updates;

use std::time::Duration;

use gpui_kit::base::Root;
use gpui_kit::{
    div, px, size, AppContext, Context, Entity, IntoElement, Modifiers, ParentElement, Render,
    Styled, TestAppContext, VisualTestContext, Window,
};
use serde_json::json;
use sone_store::{Favorite, LibraryStore};
use sone_sync::{SyncMode, SyncScope};
use tidal_client::tidal_api::FavoriteKind;

use super::{FavoritesTab, FavoritesView};
use crate::backend::AppState;
use crate::collection::test_support::{connect_library, open_library, sync_library, wait_until};
use crate::collection::Library;
use crate::pages::track_focus::TrackFocus;
use crate::playback::Player;
use crate::redraw::render_cached;
use crate::window_layout::AdaptiveLayout;

struct Harness {
    view: Entity<FavoritesView>,
    is_cached: bool,
}

impl Render for Harness {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let page = match self.is_cached {
            true => render_cached(self.view.clone(), window),
            false => div().child(self.view.clone()),
        };
        div().size_full().child(page.size_full())
    }
}

fn store_favorites(store: &LibraryStore, kind: FavoriteKind, rows: &[(u64, &str, &str)]) {
    let favorites: Vec<Favorite> = rows
        .iter()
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
    store.upsert_favorites(kind, &favorites).unwrap();
}

fn store_tracks(store: &LibraryStore) {
    store_favorites(
        store,
        FavoriteKind::Track,
        &[
            (1, "Beta", "2026-01-01"),
            (2, "Alpha", "2026-01-03"),
            (3, "Gamma", "2026-01-02"),
        ],
    );
}

fn open_view(cx: &mut TestAppContext) -> (Entity<FavoritesView>, &mut VisualTestContext) {
    open_harness(cx, false)
}

fn open_harness(
    cx: &mut TestAppContext,
    is_cached: bool,
) -> (Entity<FavoritesView>, &mut VisualTestContext) {
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    let window = cx.add_empty_window();
    let view = window.update(|window, cx| cx.new(|cx| FavoritesView::new(player, window, cx)));
    let harness = cx.new(|_| Harness {
        view: view.clone(),
        is_cached,
    });
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(harness, window, cx));
    cx.simulate_resize(size(px(1400.), px(1000.)));
    settle(cx);
    (view, cx)
}

fn apply_window_size(cx: &mut VisualTestContext, width: f32, height: f32) {
    cx.update(|_, cx| {
        AdaptiveLayout::global(cx).update(cx, |layout, cx| {
            layout.apply_viewport_size(size(px(width), px(height)), cx)
        })
    });
}

fn settle(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    redraw(cx);
}

fn redraw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    redraw(cx);
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.simulate_click(bounds.center(), Modifiers::default());
    settle(cx);
}

fn list_ids(view: &Entity<FavoritesView>, cx: &mut VisualTestContext) -> Vec<u64> {
    list_matches(view, cx)
        .into_iter()
        .map(|(_, id)| id)
        .collect()
}

fn list_matches(view: &Entity<FavoritesView>, cx: &mut VisualTestContext) -> Vec<(usize, u64)> {
    view.read_with(cx, |view, _| {
        let matches = view.tracks.matches.iter();
        matches
            .map(|row| (row.number, view.tracks.tracks[row.position].id))
            .collect()
    })
}

fn mark_synced(cx: &mut TestAppContext) {
    cx.update(|cx| {
        Library::global(cx).update(cx, |library, cx| library.mark_synced(cx));
    });
}

#[gpui_kit::test]
fn loved_tracks_are_listed_newest_first_and_sorted_by_a_click(cx: &mut TestAppContext) {
    open_library(cx, store_tracks);
    mark_synced(cx);
    let (view, cx) = open_view(cx);
    assert_eq!(list_ids(&view, cx), [2, 3, 1]);

    click(cx, "sort-Name");
    assert_eq!(list_ids(&view, cx), [2, 1, 3]);
    click(cx, "sort-Name");
    assert_eq!(list_ids(&view, cx), [3, 1, 2]);
}

#[gpui_kit::test]
fn the_chosen_sorting_is_kept(cx: &mut TestAppContext) {
    open_library(cx, store_tracks);
    mark_synced(cx);
    let (_, window_cx) = open_view(cx);
    click(window_cx, "sort-Length");
    click(window_cx, "sort-Name");

    let (view, cx) = open_view(cx);

    assert_eq!(list_ids(&view, cx), [2, 1, 3]);
}

#[gpui_kit::test]
fn a_track_unloved_from_its_row_leaves_at_once_and_returns_when_refused(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    for id in [1, 2, 3] {
        server.state().like("tracks", id);
    }
    let (view, cx) = open_view(cx);
    cx.update(|_, cx| {
        let collection = AppState::global(cx).collection.clone();
        AppState::global(cx)
            .block_on(async move { collection.sync(SyncMode::Delta, SyncScope::All).await })
            .unwrap();
    });
    wait_until(cx, |cx| list_ids(&view, cx).len() == 3);
    let held_reply = server.hold_next("DELETE", "favorites/tracks");
    server.fail_next(
        "DELETE",
        "favorites/tracks",
        fake_tidal::Fault::Status(500, "{}".into()),
    );
    settle(cx);

    click(cx, "heart-3-true");
    assert!(!list_ids(&view, cx).contains(&3));

    held_reply.release();
    wait_until(cx, |cx| list_ids(&view, cx).contains(&3));
}

#[gpui_kit::test]
fn a_track_loved_elsewhere_appears(cx: &mut TestAppContext) {
    open_library(cx, store_tracks);
    mark_synced(cx);
    let (view, cx) = open_view(cx);

    sync_library(cx, |store| {
        store_favorites(store, FavoriteKind::Track, &[(4, "New", "2026-02-01")]);
        store
            .remove_favorites(FavoriteKind::Track, &["1".into()])
            .unwrap();
    });
    settle(cx);

    assert_eq!(list_ids(&view, cx), [4, 2, 3]);
}

#[gpui_kit::test]
fn the_filter_narrows_the_list_and_keeps_its_numbers(cx: &mut TestAppContext) {
    open_library(cx, store_tracks);
    mark_synced(cx);
    let (view, cx) = open_view(cx);

    click(cx, "filter-input");
    cx.simulate_input("gam");
    cx.executor().advance_clock(Duration::from_millis(400));
    settle(cx);

    assert_eq!(list_matches(&view, cx), [(1, 3)]);
}

#[gpui_kit::test]
fn the_videos_tab_shows_the_favorite_videos(cx: &mut TestAppContext) {
    open_library(cx, |store| {
        store_tracks(store);
        store_favorites(store, FavoriteKind::Video, &[(9, "Clip", "2026-01-01")]);
    });
    mark_synced(cx);
    let (view, cx) = open_view(cx);

    click(cx, "favorites-Videos");
    settle(cx);

    view.read_with(cx, |view, _| assert_eq!(view.tab, FavoritesTab::Videos));
    assert!(cx.debug_bounds("video-card-9").is_some());
    assert!(cx.debug_bounds("track-row-3").is_none());
}

#[gpui_kit::test]
fn a_video_card_opens_its_video(cx: &mut TestAppContext) {
    open_library(cx, |store| {
        store_favorites(store, FavoriteKind::Video, &[(9, "Clip", "2026-01-01")]);
    });
    mark_synced(cx);
    let (_, cx) = open_view(cx);
    click(cx, "favorites-Videos");

    click(cx, "video-card-9");

    let opened_id = cx.update(|_, cx| {
        let video_player = crate::video::VideoPlayer::global(cx);
        let id = video_player
            .read(cx)
            .session()
            .map(|session| session.video().id);
        id
    });
    assert_eq!(opened_id, Some(9));
}

#[gpui_kit::test]
fn an_empty_collection_says_so(cx: &mut TestAppContext) {
    open_library(cx, |_| {});
    mark_synced(cx);
    let (_, cx) = open_view(cx);

    assert!(cx.debug_bounds("favorites-empty").is_some());
}

#[gpui_kit::test]
fn an_unloved_track_is_hidden_before_the_database_is_written(cx: &mut TestAppContext) {
    open_library(cx, store_tracks);
    mark_synced(cx);
    let (view, cx) = open_view(cx);

    cx.update(|_, cx| {
        Library::global(cx).update(cx, |library, cx| {
            library
                .set_favorite(FavoriteKind::Track, "3", None, false, cx)
                .detach();
        });
    });

    assert_eq!(list_ids(&view, cx), [2, 1]);
}

#[gpui_kit::test]
fn the_empty_state_waits_for_the_tracks_to_be_read(cx: &mut TestAppContext) {
    open_library(cx, store_tracks);
    mark_synced(cx);
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    let window = cx.add_empty_window();
    let view = window.update(|window, cx| cx.new(|cx| FavoritesView::new(player, window, cx)));
    view.read_with(window, |view, _| assert!(!view.tracks.is_parsed));

    window.run_until_parked();

    view.read_with(window, |view, _| assert!(view.tracks.is_parsed));
}

#[gpui_kit::test]
fn a_focused_loved_track_is_highlighted_and_the_highlight_ends(cx: &mut TestAppContext) {
    open_library(cx, store_tracks);
    mark_synced(cx);
    let (view, cx) = open_view(cx);

    view.update(cx, |view, cx| {
        view.focus = TrackFocus::new(Some(3));
        view.update_matches(cx);
    });
    assert_eq!(
        view.read_with(cx, |view, _| view.focus.highlighted_id()),
        Some(3)
    );

    cx.executor()
        .advance_clock(std::time::Duration::from_millis(2100));
    cx.run_until_parked();

    assert_eq!(
        view.read_with(cx, |view, _| view.focus.highlighted_id()),
        None
    );
}
