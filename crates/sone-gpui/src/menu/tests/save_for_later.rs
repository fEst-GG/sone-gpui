use fake_tidal::Fault;
use gpui_kit::{point, px, TestAppContext, VisualTestContext};
use tidal_client::save_for_later::{SaveForLaterRef, SaveForLaterType};

use super::{
    click, finish_animations, is_shown, list_toasts, make_track, open_track_menu, open_window,
    wait_for_toast,
};
use crate::collection::test_support::{connect_library, wait_until};
use crate::menu::entries::list_entries;
use crate::menu::{MediaTarget, MenuAnchor, MenuEntry, MenuHost, MenuTarget};
use crate::save_for_later::SavedForLater;
use crate::toast::ToastKind;

fn open_album_menu(cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        let target = MenuTarget::Media(MediaTarget::Album {
            album_id: 7,
            title: "Discovery".into(),
        });
        let anchor = MenuAnchor::Cursor(point(px(100.), px(100.)));
        MenuHost::open(target, anchor, window, cx);
    });
    finish_animations(cx);
}

fn load_saved(cx: &mut VisualTestContext) {
    cx.update(|_, cx| SavedForLater::global(cx).update(cx, |saved, cx| saved.load(cx)));
    wait_until(cx, |cx| {
        cx.update(|_, cx| SavedForLater::global(cx).read(cx).is_loaded())
    });
}

fn list_labels(
    target: &MenuTarget,
    frozen: Option<bool>,
    cx: &mut VisualTestContext,
) -> Vec<&'static str> {
    cx.update(|_, cx| {
        list_entries(target, frozen, cx)
            .into_iter()
            .filter_map(|entry| match entry {
                MenuEntry::Item(item) => Some(item.label),
                MenuEntry::Divider => None,
            })
            .collect()
    })
}

#[gpui_kit::test]
fn a_track_menu_saves_the_track_for_later(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let cx = open_window(cx, None);
    load_saved(cx);
    open_track_menu(cx, point(px(100.), px(100.)));

    click(cx, "menu-ToggleSaveForLater");

    wait_for_toast(cx, ToastKind::Success, "Saved \"tracks 7\" for later");
    assert!(server.state().is_saved_for_later("tracks", 7));
    assert!(!is_shown(cx, "context-menu"));
}

#[gpui_kit::test]
fn a_saved_album_menu_offers_the_removal(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().save_for_later("albums", 7);
    let cx = open_window(cx, None);
    load_saved(cx);
    open_album_menu(cx);

    click(cx, "menu-ToggleSaveForLater");

    wait_for_toast(
        cx,
        ToastKind::Success,
        "Removed \"Discovery\" from Save for Later",
    );
    assert!(!server.state().is_saved_for_later("albums", 7));
    assert!(!is_shown(cx, "context-menu"));
}

#[gpui_kit::test]
fn a_failed_change_shows_an_error_and_keeps_the_state(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let cx = open_window(cx, None);
    load_saved(cx);
    server.fail_next(
        "POST",
        "userCollectionSaveForLaters",
        Fault::Status(500, "{}".into()),
    );
    open_track_menu(cx, point(px(100.), px(100.)));

    click(cx, "menu-ToggleSaveForLater");

    wait_for_toast(cx, ToastKind::Error, "Failed to update Save for Later");
    assert!(!server.state().is_saved_for_later("tracks", 7));
    let reference = SaveForLaterRef::new(SaveForLaterType::Track, 7);
    let is_saved = cx.update(|_, cx| SavedForLater::global(cx).read(cx).is_saved(&reference));
    assert!(!is_saved);
    assert_eq!(list_toasts(cx).len(), 1);
}

#[gpui_kit::test]
fn a_pending_change_keeps_the_label_of_the_clicked_action(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().save_for_later("albums", 7);
    let cx = open_window(cx, None);
    load_saved(cx);
    let target = MenuTarget::Media(MediaTarget::Album {
        album_id: 7,
        title: "Discovery".into(),
    });

    let steady = list_labels(&target, Some(true), cx);
    let current = list_labels(&target, None, cx);

    assert!(steady.contains(&"Remove from Save for Later"));
    assert!(current.contains(&"Remove from Save for Later"));
    cx.update(|_, cx| {
        let reference = SaveForLaterRef::new(SaveForLaterType::Album, 7);
        SavedForLater::global(cx)
            .update(cx, |saved, cx| saved.set_saved(reference, false, cx))
            .detach();
    });
    assert!(list_labels(&target, None, cx).contains(&"Save for Later"));
    assert!(list_labels(&target, Some(true), cx).contains(&"Remove from Save for Later"));
}

#[gpui_kit::test]
fn the_item_is_offered_for_every_kind_of_target(cx: &mut TestAppContext) {
    connect_library(cx, |_| {});
    let cx = open_window(cx, None);
    let track: MenuTarget = MenuTarget::Track(Box::new(make_track(1)));
    let artist = MenuTarget::Media(MediaTarget::Artist {
        artist_id: 2,
        name: "Artist".into(),
    });

    assert!(list_labels(&track, None, cx).contains(&"Save for Later"));
    assert!(list_labels(&artist, None, cx).contains(&"Save for Later"));
}
