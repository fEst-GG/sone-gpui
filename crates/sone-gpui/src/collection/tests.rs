use std::cell::RefCell;
use std::rc::Rc;

use fake_tidal::Fault;
use gpui_kit::base::Root;
use gpui_kit::{
    div, px, size, AppContext, Context, Entity, IntoElement, Modifiers, ParentElement, Render,
    Styled, TestAppContext, VisualTestContext, Window,
};
use sone_store::Favorite;
use sone_sync::{SyncMode, SyncScope};
use tidal_client::tidal_api::{FavoriteKind, TidalTrack};

use super::test_support::{connect_library, open_library, wait_until};
use super::{HeartButton, HeartTarget, Library, RecentKind, SessionRejected};
use crate::backend::AppState;
use crate::toast::{ToastKind, Toaster};

struct Harness {
    toaster: Entity<Toaster>,
}

fn make_track() -> TidalTrack {
    serde_json::from_value(serde_json::json!({ "id": 7, "title": "Song", "duration": 180 }))
        .unwrap()
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .size_full()
            .child(HeartButton::for_row(
                "heart",
                HeartTarget::for_track(&make_track()),
            ))
            .child(self.toaster.clone())
    }
}

fn open_heart(cx: &mut TestAppContext) -> &mut VisualTestContext {
    let harness = cx.new(|cx| {
        cx.observe(&Library::global(cx), |_, _, cx| cx.notify())
            .detach();
        Harness {
            toaster: Toaster::global(cx),
        }
    });
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(harness, window, cx));
    cx.simulate_resize(size(px(800.), px(600.)));
    redraw(cx);
    cx
}

fn redraw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn is_heart_filled(cx: &mut VisualTestContext) -> bool {
    redraw(cx);
    cx.debug_bounds("heart-7-true").is_some()
}

fn click_heart(cx: &mut VisualTestContext) {
    let heart = cx
        .debug_bounds("heart-7-false")
        .or_else(|| cx.debug_bounds("heart-7-true"))
        .unwrap();
    cx.simulate_click(heart.center(), Modifiers::default());
}

fn list_toasts(cx: &mut VisualTestContext) -> Vec<(ToastKind, String)> {
    cx.update(|_, cx| Toaster::global(cx).read(cx).messages())
}

#[gpui_kit::test]
fn a_click_fills_the_heart_at_once_and_reaches_the_server(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let held_reply = server.hold_next("POST", "favorites/tracks");
    let cx = open_heart(cx);
    let read_revision = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            Library::global(cx)
                .read(cx)
                .favorites_revision(FavoriteKind::Track)
        })
    };
    let revision = read_revision(cx);

    click_heart(cx);
    assert!(is_heart_filled(cx));

    held_reply.release();
    wait_until(cx, |_| server.state().is_liked("tracks", 7));
    wait_until(cx, |cx| read_revision(cx) > revision);
    assert!(is_heart_filled(cx));
    assert!(list_toasts(cx).is_empty());
}

#[gpui_kit::test]
fn a_rejected_like_empties_the_heart_and_says_so(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.fail_next("POST", "favorites/tracks", Fault::Status(500, "{}".into()));
    let cx = open_heart(cx);

    click_heart(cx);
    wait_until(cx, |cx| !list_toasts(cx).is_empty());
    wait_until(cx, |cx| !is_heart_filled(cx));

    assert_eq!(
        list_toasts(cx),
        [(
            ToastKind::Error,
            "Failed to update Loved tracks".to_string()
        )]
    );
    assert!(!server.state().is_liked("tracks", 7));
}

#[gpui_kit::test]
fn a_toast_leaves_by_itself(cx: &mut TestAppContext) {
    open_library(cx, |_| {});
    let cx = open_heart(cx);
    cx.update(|_, cx| Toaster::show("Saved", ToastKind::Success, cx));
    redraw(cx);
    assert!(cx.debug_bounds("toast-0").is_some());

    cx.executor()
        .advance_clock(std::time::Duration::from_secs(4));
    cx.run_until_parked();

    assert!(list_toasts(cx).is_empty());
}

#[gpui_kit::test]
fn a_like_made_elsewhere_fills_the_heart_after_a_sync(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let cx = open_heart(cx);
    assert!(!is_heart_filled(cx));
    server.state().like("tracks", 7);

    cx.update(|_, cx| {
        let collection = AppState::global(cx).collection.clone();
        AppState::global(cx).block_on(async move {
            collection
                .sync(SyncMode::Delta, SyncScope::Favorites)
                .await
                .unwrap();
        });
    });

    wait_until(cx, is_heart_filled);
}

#[gpui_kit::test]
fn a_rejected_session_is_reported(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().access_token = "another".into();
    server.state().refresh_token = "another".into();
    let cx = open_heart(cx);
    let rejection_count = Rc::new(RefCell::new(0));
    let _subscription = cx.update(|_, cx| {
        let rejection_count = rejection_count.clone();
        cx.subscribe(&Library::global(cx), move |_, _: &SessionRejected, _| {
            *rejection_count.borrow_mut() += 1;
        })
    });

    click_heart(cx);

    wait_until(cx, |_| *rejection_count.borrow() > 0);
    wait_until(cx, |cx| !is_heart_filled(cx));
}

#[gpui_kit::test]
fn favorites_count_as_loading_until_their_rows_are_read(cx: &mut TestAppContext) {
    open_library(cx, |_| {});
    let is_loading = |library: &Library| library.is_loading_favorites(FavoriteKind::Track);
    let library = cx.update(|cx| Library::global(cx));
    assert!(library.read_with(cx, |library, _| is_loading(library)));

    library.update(cx, |library, cx| library.mark_synced(cx));
    assert!(!library.read_with(cx, |library, _| is_loading(library)));

    library.update(cx, |library, cx| library.restore(cx));
    assert!(library.read_with(cx, |library, _| is_loading(library)));
    cx.run_until_parked();
    assert!(!library.read_with(cx, |library, _| is_loading(library)));
}

#[gpui_kit::test]
fn the_rows_of_loved_tracks_stay_in_the_store(cx: &mut TestAppContext) {
    let kinds = [
        FavoriteKind::Track,
        FavoriteKind::Video,
        FavoriteKind::Album,
    ];
    open_library(cx, |store| {
        for kind in kinds {
            let favorite = Favorite {
                id: "7".into(),
                added_at: "2026-01-01".into(),
                item: serde_json::json!({ "id": 7, "title": "Song" }),
            };
            store.upsert_favorites(kind, &[favorite]).unwrap();
        }
    });
    let library = cx.update(|cx| Library::global(cx));
    cx.run_until_parked();

    let kept_row_counts = library.read_with(cx, |library, _| {
        assert!(kinds.iter().all(|kind| library.is_favorite(*kind, "7")));
        kinds.map(|kind| library.favorites[&kind].kept_rows.len())
    });

    assert_eq!(kept_row_counts, [0, 0, 1]);
}

#[gpui_kit::test]
fn signing_out_empties_the_hearts_and_the_recents(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().like("tracks", 7);
    let cx = open_heart(cx);
    let collection = cx.update(|_, cx| AppState::global(cx).collection.clone());
    cx.update(|_, cx| {
        Library::global(cx).update(cx, |library, cx| {
            library.push_recent(RecentKind::Playlists, "a", cx);
            library.push_opened("album-1", cx);
        })
    });
    cx.update(|_, cx| Library::request_sync(sone_sync::SyncTrigger::Manual, cx));
    wait_until(cx, is_heart_filled);

    cx.update(|_, cx| {
        AppState::global(cx)
            .block_on(async move { collection.sign_out().await })
            .unwrap()
    });
    wait_until(cx, |cx| !is_heart_filled(cx));

    cx.update(|_, cx| {
        let library = Library::global(cx).read(cx);
        assert!(library.recent_ids(RecentKind::Playlists).is_empty());
        assert!(library.opened_keys().is_empty());
        assert!(!library.is_favorite(FavoriteKind::Track, "7"));
    });
}
