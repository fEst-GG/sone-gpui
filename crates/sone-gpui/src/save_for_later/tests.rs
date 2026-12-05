use std::cell::RefCell;
use std::rc::Rc;

use fake_tidal::{FakeTidal, Fault};
use gpui_kit::{TestAppContext, VisualTestContext};
use sone_core::ErrorKind;
use tidal_client::save_for_later::{SaveForLaterRef, SaveForLaterType};

use super::SavedForLater;
use crate::collection::test_support::{connect_library, wait_until};

type Outcome = Rc<RefCell<Option<Result<(), ErrorKind>>>>;

fn make_album_ref(id: u64) -> SaveForLaterRef {
    SaveForLaterRef::new(SaveForLaterType::Album, id)
}

fn start(cx: &mut TestAppContext) -> (FakeTidal, &mut VisualTestContext) {
    let server = connect_library(cx, |_| {});
    (server, cx.add_empty_window())
}

fn load_ids(cx: &mut VisualTestContext) {
    cx.update(|_, cx| SavedForLater::global(cx).update(cx, |saved, cx| saved.load(cx)));
    wait_until(cx, |cx| {
        cx.update(|_, cx| SavedForLater::global(cx).read(cx).is_loaded())
    });
}

fn is_saved(cx: &mut VisualTestContext, reference: &SaveForLaterRef) -> bool {
    cx.update(|_, cx| SavedForLater::global(cx).read(cx).is_saved(reference))
}

fn read_count(cx: &mut VisualTestContext) -> usize {
    cx.update(|_, cx| SavedForLater::global(cx).read(cx).count())
}

fn begin_change(cx: &mut VisualTestContext, reference: SaveForLaterRef, is_saved: bool) -> Outcome {
    let outcome = Outcome::default();
    let slot = outcome.clone();
    cx.update(|_, cx| {
        let task = SavedForLater::global(cx)
            .update(cx, |saved, cx| saved.set_saved(reference, is_saved, cx));
        cx.spawn(async move |_| *slot.borrow_mut() = Some(task.await))
            .detach();
    });
    outcome
}

fn change(
    cx: &mut VisualTestContext,
    reference: SaveForLaterRef,
    is_saved: bool,
) -> Result<(), ErrorKind> {
    let outcome = begin_change(cx, reference, is_saved);
    finish(cx, &outcome)
}

fn finish(cx: &mut VisualTestContext, outcome: &Outcome) -> Result<(), ErrorKind> {
    wait_until(cx, |_| outcome.borrow().is_some());
    let result = outcome.borrow_mut().take().unwrap();
    result
}

fn fail_next(server: &FakeTidal, method: &str) {
    server.fail_next(
        method,
        "userCollectionSaveForLaters",
        Fault::Status(500, "{}".into()),
    );
}

#[gpui_kit::test]
fn the_ids_load_from_the_server_and_reset_on_sign_out(cx: &mut TestAppContext) {
    let (server, cx) = start(cx);
    server.state().save_for_later("albums", 1);
    assert!(!cx.update(|_, cx| SavedForLater::global(cx).read(cx).is_loaded()));

    load_ids(cx);

    assert!(is_saved(cx, &make_album_ref(1)));
    assert_eq!(read_count(cx), 1);
    cx.update(|_, cx| SavedForLater::global(cx).update(cx, |saved, cx| saved.reset(cx)));
    assert!(!cx.update(|_, cx| SavedForLater::global(cx).read(cx).is_loaded()));
    assert!(!is_saved(cx, &make_album_ref(1)));
}

#[gpui_kit::test]
fn a_change_shows_at_once_and_reaches_the_server(cx: &mut TestAppContext) {
    let (server, cx) = start(cx);
    load_ids(cx);

    let outcome = begin_change(cx, make_album_ref(2), true);
    assert!(is_saved(cx, &make_album_ref(2)));
    assert_eq!(finish(cx, &outcome), Ok(()));
    assert!(server.state().is_saved_for_later("albums", 2));

    assert_eq!(change(cx, make_album_ref(2), false), Ok(()));
    assert!(!is_saved(cx, &make_album_ref(2)));
    assert!(!server.state().is_saved_for_later("albums", 2));
}

#[gpui_kit::test]
fn a_failed_change_is_taken_back(cx: &mut TestAppContext) {
    let (server, cx) = start(cx);
    server.state().save_for_later("albums", 1);
    load_ids(cx);

    fail_next(&server, "POST");
    assert_eq!(change(cx, make_album_ref(2), true), Err(ErrorKind::Server));
    assert!(!is_saved(cx, &make_album_ref(2)));

    fail_next(&server, "DELETE");
    assert_eq!(change(cx, make_album_ref(1), false), Err(ErrorKind::Server));
    assert!(is_saved(cx, &make_album_ref(1)));
}

#[gpui_kit::test]
fn a_change_before_the_ids_load_reaches_the_server_only(cx: &mut TestAppContext) {
    let (server, cx) = start(cx);

    assert_eq!(change(cx, make_album_ref(2), true), Ok(()));

    assert!(server.state().is_saved_for_later("albums", 2));
    assert!(!cx.update(|_, cx| SavedForLater::global(cx).read(cx).is_loaded()));
    assert_eq!(read_count(cx), 0);
}

#[gpui_kit::test]
fn references_seen_on_a_page_join_a_load_that_finishes_later(cx: &mut TestAppContext) {
    let (server, cx) = start(cx);
    server.state().save_for_later("albums", 1);
    cx.update(|_, cx| {
        SavedForLater::global(cx).update(cx, |saved, cx| {
            saved.note_present([make_album_ref(9)], cx);
            saved.load_if_missing(cx);
        })
    });
    wait_until(cx, |cx| {
        cx.update(|_, cx| SavedForLater::global(cx).read(cx).is_loaded())
    });

    assert!(is_saved(cx, &make_album_ref(1)));
    assert!(is_saved(cx, &make_album_ref(9)));
}

#[gpui_kit::test]
fn a_failed_unsave_restores_only_its_own_reference(cx: &mut TestAppContext) {
    let (server, cx) = start(cx);
    server.state().save_for_later("albums", 1);
    load_ids(cx);
    fail_next(&server, "DELETE");

    let unsave_outcome = begin_change(cx, make_album_ref(1), false);
    assert_eq!(change(cx, make_album_ref(3), true), Ok(()));
    let result = finish(cx, &unsave_outcome);

    assert_eq!(result, Err(ErrorKind::Server));
    assert!(is_saved(cx, &make_album_ref(1)));
    assert!(is_saved(cx, &make_album_ref(3)));
    assert_eq!(read_count(cx), 2);
}

#[gpui_kit::test]
fn a_page_requested_before_a_removal_does_not_bring_the_reference_back(cx: &mut TestAppContext) {
    let (server, cx) = start(cx);
    server.state().save_for_later("albums", 1);
    load_ids(cx);
    assert_eq!(change(cx, make_album_ref(1), false), Ok(()));

    cx.update(|_, cx| {
        SavedForLater::global(cx)
            .update(cx, |saved, cx| saved.note_present([make_album_ref(1)], cx))
    });

    assert!(!is_saved(cx, &make_album_ref(1)));
}
