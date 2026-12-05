use fake_tidal::{FakeTidal, Fault};
use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use tidal_client::save_for_later::{SaveForLaterRef, SaveForLaterType};

use super::now_playing::{build_track, hold_streams, read_current_track};
use super::playing::focus;
use super::{
    build_albums, build_row, draw, open_tv, press, read_focus, serve_album_tracks, wait_for,
};
use crate::collection::test_support::wait_until;
use crate::navigation::AppView;
use crate::pages::test_support::click;
use crate::playback::{PlaybackSource, Player};
use crate::save_for_later::SavedForLater;
use crate::tv::save_for_later::TvSaveForLater;
use crate::tv::TvShell;

fn serve_saved(cx: &mut TestAppContext, albums: std::ops::Range<u64>) -> FakeTidal {
    let server = serve_album_tracks(cx);
    for id in albums {
        server.state().save_for_later("albums", id);
    }
    server
}

fn open_view(shell: &Entity<TvShell>, view: AppView, cx: &mut VisualTestContext) {
    shell.update(cx, |shell, cx| shell.open(view, cx));
    press(cx, "");
}

fn open_collection(shell: &Entity<TvShell>, cx: &mut VisualTestContext) {
    open_view(shell, AppView::Library, cx);
    wait_for(cx, "tv-collection-loved");
}

fn stacked_views(shell: &Entity<TvShell>, cx: &mut VisualTestContext) -> Vec<AppView> {
    shell.read_with(cx, |shell, _| {
        shell.stack.iter().map(|entry| entry.view.clone()).collect()
    })
}

#[gpui_kit::test]
fn the_collection_ends_with_a_save_for_later_row_of_labeled_cards(cx: &mut TestAppContext) {
    let server = serve_saved(cx, 1..3);
    server.state().save_for_later("artists", 5);
    let (shell, _, cx) = open_tv(cx, vec![]);

    open_collection(&shell, cx);
    wait_for(cx, "tv-saved-row-2");

    let loved = cx.debug_bounds("tv-collection-loved").unwrap();
    assert!(cx.debug_bounds("tv-saved-row-0").unwrap().origin.y > loved.origin.y);
}

#[gpui_kit::test]
fn the_list_labels_each_card_with_its_kind(cx: &mut TestAppContext) {
    let server = serve_saved(cx, 1..3);
    server.state().save_for_later("artists", 5);
    let (shell, _, cx) = open_tv(cx, vec![]);

    open_view(&shell, AppView::SaveForLater, cx);
    wait_for(cx, "tv-saved-2");

    let screen = shell.read_with(cx, |shell, _| shell.stack.last().unwrap().screen.clone());
    let list = screen.downcast::<TvSaveForLater>().unwrap();
    let eyebrows: Vec<_> = list.read_with(cx, |list, _| {
        list.cards()
            .unwrap()
            .cards()
            .iter()
            .map(|card| card.eyebrow.clone().unwrap().to_string())
            .collect()
    });
    assert_eq!(eyebrows, ["Artist", "Album", "Album"]);
}

#[gpui_kit::test]
fn the_save_for_later_row_is_hidden_while_nothing_is_saved(cx: &mut TestAppContext) {
    let _server = serve_saved(cx, 0..0);
    let (shell, _, cx) = open_tv(cx, vec![]);

    open_collection(&shell, cx);
    wait_for(cx, "tv-empty");

    assert!(cx.debug_bounds("tv-saved-row-0").is_none());
}

#[gpui_kit::test]
fn a_row_shows_ten_cards_and_view_all_opens_the_whole_list(cx: &mut TestAppContext) {
    let _server = serve_saved(cx, 1..13);
    let (shell, _, cx) = open_tv(cx, vec![]);
    open_collection(&shell, cx);
    wait_for(cx, "tv-saved-row-10");

    assert!(cx.debug_bounds("tv-saved-row-11").is_none());
    focus(&shell, "tv-saved-row-10", cx);
    press(cx, "enter");
    wait_for(cx, "tv-saved-11");

    assert_eq!(
        stacked_views(&shell, cx),
        [AppView::Library, AppView::SaveForLater]
    );
}

#[gpui_kit::test]
fn removing_the_focused_row_card_moves_focus_to_the_one_before(cx: &mut TestAppContext) {
    let _server = serve_saved(cx, 1..3);
    let (shell, _, cx) = open_tv(cx, vec![]);
    open_collection(&shell, cx);
    wait_for(cx, "tv-saved-row-1");
    wait_until(cx, |cx| {
        cx.update(|_, cx| SavedForLater::global(cx).read(cx).is_loaded())
    });
    focus(&shell, "tv-saved-row-1", cx);

    cx.update(|_, cx| {
        let reference = SaveForLaterRef::new(SaveForLaterType::Album, 1);
        SavedForLater::global(cx)
            .update(cx, |saved, cx| saved.set_saved(reference, false, cx))
            .detach();
    });
    press(cx, "");

    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-saved-row-0"));
}

#[gpui_kit::test]
fn a_short_row_has_no_view_all(cx: &mut TestAppContext) {
    let _server = serve_saved(cx, 1..4);
    let (shell, _, cx) = open_tv(cx, vec![]);
    open_collection(&shell, cx);
    wait_for(cx, "tv-saved-row-2");

    assert!(cx.debug_bounds("tv-saved-row-3").is_none());
}

#[gpui_kit::test]
fn the_list_loads_its_next_page_by_cursor(cx: &mut TestAppContext) {
    let server = serve_saved(cx, 1..13);
    server.state().saved_page_size = 5;
    let (shell, _, cx) = open_tv(cx, vec![]);

    open_view(&shell, AppView::SaveForLater, cx);
    wait_for(cx, "tv-saved-4");
    wait_until(cx, |cx| {
        press(cx, "down");
        cx.debug_bounds("tv-saved-11").is_some()
    });

    let pages = server.requests_to("GET", "userCollectionSaveForLaters");
    assert!(pages
        .iter()
        .any(|request| request.target().contains("page%5Bcursor%5D=10")));
}

#[gpui_kit::test]
fn an_empty_list_says_so(cx: &mut TestAppContext) {
    let _server = serve_saved(cx, 0..0);
    let (shell, _, cx) = open_tv(cx, vec![]);

    open_view(&shell, AppView::SaveForLater, cx);
    wait_for(cx, "tv-empty");

    assert!(cx.debug_bounds("tv-saved-0").is_none());
}

#[gpui_kit::test]
fn a_failed_list_offers_retry(cx: &mut TestAppContext) {
    let server = serve_saved(cx, 1..3);
    for _ in 0..2 {
        server.fail_next(
            "GET",
            "userCollectionSaveForLaters",
            Fault::Status(500, "{}".into()),
        );
    }
    let (shell, _, cx) = open_tv(cx, vec![]);

    open_view(&shell, AppView::SaveForLater, cx);
    wait_for(cx, "tv-retry");
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-retry"));
    press(cx, "enter");
    wait_for(cx, "tv-saved-1");

    assert!(cx.debug_bounds("tv-retry").is_none());
}

#[gpui_kit::test]
fn the_list_opens_on_its_first_card_and_moves_with_the_arrows(cx: &mut TestAppContext) {
    let _server = serve_saved(cx, 1..4);
    let (shell, _, cx) = open_tv(cx, vec![]);

    open_view(&shell, AppView::SaveForLater, cx);
    wait_for(cx, "tv-saved-2");
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-saved-0"));
    press(cx, "right right left");

    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-saved-1"));
}

#[gpui_kit::test]
fn removing_the_last_card_from_its_menu_moves_focus_to_the_one_before(cx: &mut TestAppContext) {
    let _server = serve_saved(cx, 1..4);
    let (shell, _, cx) = open_tv(cx, vec![]);
    open_view(&shell, AppView::SaveForLater, cx);
    wait_for(cx, "tv-saved-2");
    cx.update(|_, cx| {
        let saved = SavedForLater::global(cx);
        saved.update(cx, |saved, cx| saved.load(cx));
    });
    wait_until(cx, |cx| {
        cx.update(|_, cx| SavedForLater::global(cx).read(cx).is_loaded())
    });
    focus(&shell, "tv-saved-2", cx);

    press(cx, "menu");
    wait_for(cx, "menu-ToggleSaveForLater");
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(300));
    draw(cx);
    click(cx, "menu-ToggleSaveForLater");
    wait_until(cx, |cx| {
        press(cx, "");
        cx.debug_bounds("tv-saved-2").is_none()
    });

    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-saved-1"));
}

#[gpui_kit::test]
fn a_saved_item_is_removed_from_the_list_at_once(cx: &mut TestAppContext) {
    let _server = serve_saved(cx, 1..3);
    let (shell, _, cx) = open_tv(cx, vec![]);
    open_view(&shell, AppView::SaveForLater, cx);
    wait_for(cx, "tv-saved-1");
    wait_until(cx, |cx| {
        cx.update(|_, cx| SavedForLater::global(cx).read(cx).is_loaded())
    });

    cx.update(|_, cx| {
        let reference = SaveForLaterRef::new(SaveForLaterType::Album, 2);
        SavedForLater::global(cx)
            .update(cx, |saved, cx| saved.set_saved(reference, false, cx))
            .detach();
    });
    press(cx, "");

    assert!(cx.debug_bounds("tv-saved-1").is_none());
    assert!(cx.debug_bounds("tv-saved-0").is_some());
}

#[gpui_kit::test]
fn a_card_menu_offers_save_for_later(cx: &mut TestAppContext) {
    let (_, _, cx) = open_tv(cx, vec![build_row("First", build_albums(1..4))]);

    press(cx, "menu");

    wait_for(cx, "menu-ToggleSaveForLater");
}

fn start_saved_queue(player: &Entity<Player>, cx: &mut VisualTestContext) {
    let tracks = (1..4)
        .map(|id| serde_json::from_value(build_track(id)).unwrap())
        .collect();
    let source = PlaybackSource {
        kind: "save-for-later".into(),
        id: "save-for-later".into(),
        name: "Save for Later".into(),
    };
    player.update(cx, |player, cx| player.play_queue(tracks, 0, source, cx));
    wait_until(cx, |cx| read_current_track(player, cx) == Some(1));
}

#[gpui_kit::test]
fn playing_from_returns_to_the_open_save_for_later_list(cx: &mut TestAppContext) {
    let _streams = hold_streams(cx);
    let _server = serve_saved(cx, 1..3);
    let (shell, player, cx) = open_tv(cx, vec![]);
    open_collection(&shell, cx);
    open_view(&shell, AppView::SaveForLater, cx);
    wait_for(cx, "tv-saved-1");
    start_saved_queue(&player, cx);
    shell.update(cx, |shell, cx| shell.show_now_playing(cx));
    wait_for(cx, "tv-playing-from");

    focus(&shell, "tv-playing-from", cx);
    press(cx, "enter");

    assert_eq!(
        stacked_views(&shell, cx),
        [AppView::Library, AppView::SaveForLater]
    );
    assert!(cx.debug_bounds("tv-now-playing-title").is_none());
    wait_for(cx, "tv-saved-1");
}

#[gpui_kit::test]
fn playing_from_an_album_opens_the_album(cx: &mut TestAppContext) {
    let _streams = hold_streams(cx);
    let _server = serve_album_tracks(cx);
    let (shell, player, cx) = open_tv(cx, vec![]);
    super::now_playing::start_queue(&player, cx);
    shell.update(cx, |shell, cx| shell.show_now_playing(cx));
    wait_for(cx, "tv-playing-from");

    focus(&shell, "tv-playing-from", cx);
    press(cx, "enter");

    wait_for(cx, "tv-track-2");
}
