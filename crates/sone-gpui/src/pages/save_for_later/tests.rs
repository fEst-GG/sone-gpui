use fake_tidal::FakeTidal;
use gpui_kit::{AppContext, ScrollHandle, TestAppContext, VisualTestContext};
use tidal_client::save_for_later::SavedKind;

use super::SaveForLaterView;
use crate::collection::test_support::{connect_library, wait_until};
use crate::pages::loading::LoadState;
use crate::pages::test_support::{click, hover, is_shown, open_page, open_player, read_bounds};
use crate::pages::PageScroll;
use crate::save_for_later::SavedForLater;

fn open_view(
    cx: &mut TestAppContext,
    fill: impl FnOnce(&mut fake_tidal::FakeState),
) -> (
    FakeTidal,
    gpui_kit::Entity<SaveForLaterView>,
    &mut VisualTestContext,
) {
    let server = connect_library(cx, |_| {});
    fill(&mut server.state());
    let player = open_player(cx);
    let view = cx.new(|cx| SaveForLaterView::new(player, PageScroll(ScrollHandle::new()), cx));
    let cx = open_page(cx, view.clone().into());
    wait_until(cx, |cx| {
        view.read_with(cx, |view, _| matches!(view.state, LoadState::Ready(())))
    });
    (server, view, cx)
}

fn has_loaded_references(cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| SavedForLater::global(cx).read(cx).is_loaded())
}

#[gpui_kit::test]
fn the_page_lists_the_saved_items_with_their_kind(cx: &mut TestAppContext) {
    let (_, _, cx) = open_view(cx, |state| {
        state.save_for_later("albums", 1);
        state.save_for_later("artists", 2);
    });
    wait_until(cx, has_loaded_references);

    assert!(is_shown(cx, "saved-albums:1"));
    assert!(is_shown(cx, "saved-artists:2"));
}

#[gpui_kit::test]
fn the_filter_keeps_one_kind_of_item(cx: &mut TestAppContext) {
    let (_, _, cx) = open_view(cx, |state| {
        state.save_for_later("albums", 1);
        state.save_for_later("artists", 2);
    });
    wait_until(cx, has_loaded_references);

    click(cx, "save-for-later-filter-Artists");

    assert!(is_shown(cx, "saved-artists:2"));
    assert!(!is_shown(cx, "saved-albums:1"));
}

#[gpui_kit::test]
fn a_filter_without_matches_says_so(cx: &mut TestAppContext) {
    let (_, _, cx) = open_view(cx, |state| state.save_for_later("albums", 1));
    wait_until(cx, has_loaded_references);

    click(cx, "save-for-later-filter-Videos");

    assert!(is_shown(cx, "save-for-later-empty"));
}

#[gpui_kit::test]
fn an_empty_list_says_nothing_is_saved(cx: &mut TestAppContext) {
    let (_, _, cx) = open_view(cx, |_| {});
    wait_until(cx, has_loaded_references);

    assert!(is_shown(cx, "save-for-later-empty"));
}

#[gpui_kit::test]
fn paging_goes_on_while_the_filter_hides_every_loaded_item(cx: &mut TestAppContext) {
    let (_, view, cx) = open_view(cx, |state| {
        state.saved_page_size = 2;
        state.save_for_later("albums", 1);
        state.save_for_later("albums", 2);
        state.save_for_later("artists", 3);
    });
    wait_until(cx, has_loaded_references);
    view.update(cx, |view, cx| view.set_filter(Some(SavedKind::Artist), cx));

    wait_until(cx, |cx| is_shown(cx, "saved-artists:3"));
}

#[gpui_kit::test]
fn a_saved_track_card_has_a_heart(cx: &mut TestAppContext) {
    let (_, _, cx) = open_view(cx, |state| state.save_for_later("tracks", 5));
    wait_until(cx, has_loaded_references);
    let card = read_bounds(cx, "saved-tracks:5").center();

    hover(cx, card);

    assert!(is_shown(cx, "heart-5-false"));
}

#[gpui_kit::test]
fn removing_from_a_card_unsaves_the_item(cx: &mut TestAppContext) {
    let (server, _, cx) = open_view(cx, |state| state.save_for_later("albums", 1));
    wait_until(cx, has_loaded_references);
    let card = read_bounds(cx, "saved-albums:1").center();
    hover(cx, card);

    click(cx, "saved-albums:1-remove");

    wait_until(cx, |_| !server.state().is_saved_for_later("albums", 1));
    assert!(!is_shown(cx, "saved-albums:1"));
}

#[gpui_kit::test]
fn an_item_saved_while_the_page_is_open_stays_visible(cx: &mut TestAppContext) {
    let (server, view, cx) = open_view(cx, |state| state.save_for_later("albums", 1));
    wait_until(cx, has_loaded_references);
    let reference = view.read_with(cx, |view, _| view.items[0].reference.clone());
    change_saved(cx, &reference, false);
    wait_until(cx, |_| !server.state().is_saved_for_later("albums", 1));
    assert!(!is_shown(cx, "saved-albums:1"));

    change_saved(cx, &reference, true);

    wait_until(cx, |_| server.state().is_saved_for_later("albums", 1));
    assert!(is_shown(cx, "saved-albums:1"));
}

fn change_saved(
    cx: &mut VisualTestContext,
    reference: &tidal_client::save_for_later::SaveForLaterRef,
    is_saved: bool,
) {
    cx.update(|_, cx| {
        SavedForLater::global(cx)
            .update(cx, |saved, cx| {
                saved.set_saved(reference.clone(), is_saved, cx)
            })
            .detach();
    });
}

#[gpui_kit::test]
fn a_failed_first_page_offers_a_retry(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    cx.update(|cx| SavedForLater::global(cx).update(cx, |saved, cx| saved.load(cx)));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !cx.update(|cx| SavedForLater::global(cx).read(cx).is_loaded()) {
        assert!(std::time::Instant::now() < deadline, "the ids never loaded");
        cx.run_until_parked();
    }
    server.fail_next(
        "GET",
        "userCollectionSaveForLaters",
        fake_tidal::Fault::Status(500, "{}".to_string()),
    );
    let player = open_player(cx);
    let view = cx.new(|cx| SaveForLaterView::new(player, PageScroll(ScrollHandle::new()), cx));
    let cx = open_page(cx, view.into());

    wait_until(cx, |cx| is_shown(cx, "save-for-later-retry"));
    click(cx, "save-for-later-retry");

    wait_until(cx, |cx| is_shown(cx, "save-for-later-empty"));
}
