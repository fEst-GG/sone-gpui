use std::time::Duration;

use fake_tidal::{FakeFolder, FakeTidal, Fault};
use gpui_kit::{point, px, TestAppContext, VisualTestContext};
use sone_store::{FolderItem, ROOT_FOLDER_ID};

use super::{
    click, find, finish_animations, is_shown, list_toasts, open_playlist, right_click,
    sync_account, wait_for_toast,
};
use crate::collection::test_support::{connect_library, wait_until};
use crate::collection::Library;
use crate::menu::{MenuAnchor, MenuHost, MenuTarget, PlaylistDraft};
use crate::navigation::{PlaylistFolder, PlaylistSummary};
use crate::toast::ToastKind;

#[gpui_kit::test]
fn the_clicked_track_leaves_the_playlist(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let cx = open_playlist(cx, &server, &[10, 20, 30, 20, 40]);

    for expected_items in [vec![10, 20, 30, 40], vec![10, 30, 40]] {
        let row: &'static str = match expected_items.len() {
            4 => "track-row-3",
            _ => "track-row-1",
        };
        let position = find(cx, row).center();
        right_click(cx, position);
        click(cx, "menu-RemoveFromPlaylist");
        wait_until(cx, |_| {
            server.state().playlists["p"].items == expected_items
        });
        let next_row: &'static str = format!("track-row-{}", expected_items.len()).leak();
        wait_until(cx, |cx| !is_shown(cx, next_row));
    }

    assert!(list_toasts(cx)
        .iter()
        .all(|(kind, _)| *kind == ToastKind::Success));
}

#[gpui_kit::test]
fn a_removal_from_a_list_changed_elsewhere_is_refused(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let cx = open_playlist(cx, &server, &[10, 20, 30]);
    server
        .state()
        .edit_playlist("p", |playlist| playlist.items.insert(0, 99));

    let position = find(cx, "track-row-1").center();
    right_click(cx, position);
    click(cx, "menu-RemoveFromPlaylist");

    wait_for_toast(
        cx,
        ToastKind::Error,
        "The playlist was changed elsewhere. Try again.",
    );
    assert_eq!(server.state().playlists["p"].items, [99, 10, 20, 30]);
    wait_until(cx, |cx| is_shown(cx, "track-row-3"));
}

#[gpui_kit::test]
fn a_second_click_on_the_button_closes_its_menu(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let cx = open_playlist(cx, &server, &[10, 20]);

    click(cx, "anchor-track-more-0");
    assert!(is_shown(cx, "context-menu"));
    click(cx, "anchor-track-more-0");
    assert!(!is_shown(cx, "context-menu"));
    click(cx, "anchor-track-add-0");
    assert!(is_shown(cx, "picker"));
    click(cx, "anchor-track-add-0");
    assert!(!is_shown(cx, "picker"));
}

#[gpui_kit::test]
fn a_track_already_in_the_playlist_is_added_again_on_request(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let cx = open_playlist(cx, &server, &[10, 20]);

    click(cx, "anchor-track-add-0");
    click(cx, "picker-row-p");
    wait_for_toast(cx, ToastKind::Info, "Already in \"Road\"");
    assert_eq!(server.state().playlists["p"].items, [10, 20]);

    click(cx, "toast-action-0");
    wait_for_toast(cx, ToastKind::Success, "Added to \"Road\" again");
    assert_eq!(server.state().playlists["p"].items, [10, 20, 10]);
}

#[gpui_kit::test]
fn a_new_playlist_receives_the_track(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let cx = open_playlist(cx, &server, &[10, 20]);

    click(cx, "anchor-track-add-1");
    click(cx, "picker-create");
    finish_animations(cx);
    click(cx, "dialog-save");
    assert!(is_shown(cx, "playlist-dialog"));
    cx.simulate_input("Night");
    click(cx, "dialog-public-false");
    click(cx, "dialog-save");

    wait_for_toast(cx, ToastKind::Success, "Created playlist \"Night\"");
    assert!(!is_shown(cx, "playlist-dialog"));
    assert!(!is_shown(cx, "picker"));
    let state = server.state();
    let created_playlist = state.playlists.values().find(|p| p.title == "Night");
    let created_playlist = created_playlist.unwrap();
    assert_eq!(created_playlist.items, [20]);
    assert!(created_playlist.is_public);
}

#[gpui_kit::test]
fn an_edited_playlist_keeps_its_dialog_open_when_the_server_refuses(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let cx = open_playlist(cx, &server, &[10]);
    server.fail_next("PATCH", "/playlists/p", Fault::Status(500, "{}".into()));
    cx.update(|window, cx| {
        let playlist = PlaylistSummary {
            uuid: "p".into(),
            title: "Road".into(),
            ..PlaylistSummary::default()
        };
        MenuHost::open_playlist_dialog(PlaylistDraft::Existing(playlist), window, cx);
    });
    finish_animations(cx);

    cx.simulate_input("s");
    click(cx, "dialog-save");
    wait_until(cx, |cx| {
        find(cx, "playlist-dialog");
        cx.debug_bounds("dialog-error").is_some()
    });

    click(cx, "dialog-save");
    wait_for_toast(cx, ToastKind::Success, "Updated playlist \"Roads\"");
}

fn find_folder_id(cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|_, cx| {
        let entries = Library::global(cx).read(cx).root_entries();
        entries.iter().find_map(|entry| match &entry.item {
            FolderItem::Folder(folder) => Some(folder.id.clone()),
            FolderItem::Playlist(_) => None,
        })
    })
}

#[gpui_kit::test]
fn a_playlist_is_moved_into_a_new_folder_that_is_then_deleted(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let cx = open_playlist(cx, &server, &[10]);

    click(cx, "playlist-More");
    finish_animations(cx);
    click(cx, "menu-MoveToFolder");
    click(cx, "picker-create");
    finish_animations(cx);
    cx.simulate_input("Trips");
    click(cx, "dialog-save");
    wait_for_toast(cx, ToastKind::Success, "Moved \"Road\" to \"Trips\"");
    wait_until(cx, |cx| find_folder_id(cx).is_some());
    let folder_id = find_folder_id(cx).unwrap();
    assert_eq!(server.state().playlists["p"].folder_id, folder_id);

    cx.update(|window, cx| {
        let target = MenuTarget::Folder(PlaylistFolder {
            id: folder_id.clone(),
            name: "Trips".into(),
            total_number_of_items: Some(1),
        });
        MenuHost::open(
            target,
            MenuAnchor::Cursor(point(px(50.), px(50.))),
            window,
            cx,
        );
    });
    finish_animations(cx);
    click(cx, "menu-DeleteFolder");
    click(cx, "confirm-cancel");
    assert!(is_shown(cx, "context-menu"));
    click(cx, "menu-DeleteFolder");
    click(cx, "confirm-delete");
    wait_for_toast(cx, ToastKind::Success, "Deleted \"Trips\"");
    assert!(server.state().folders.is_empty());
    wait_until(cx, |cx| find_folder_id(cx).is_none());
}

#[gpui_kit::test]
fn a_playlist_is_moved_back_to_the_root(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server
        .state()
        .folders
        .insert("f".into(), FakeFolder { name: "F".into() });
    let cx = open_playlist(cx, &server, &[10]);
    server
        .state()
        .edit_playlist("p", |p| p.folder_id = "f".into());
    sync_account(cx);

    click(cx, "playlist-More");
    finish_animations(cx);
    click(cx, "menu-MoveToFolder");
    click(cx, "picker-root");

    wait_for_toast(cx, ToastKind::Success, "Moved \"Road\" to Playlists");
    assert_eq!(server.state().playlists["p"].folder_id, ROOT_FOLDER_ID);
    cx.executor().advance_clock(Duration::from_millis(600));
    cx.run_until_parked();
    assert!(!is_shown(cx, "picker"));
}

#[gpui_kit::test]
fn a_failure_is_reported_after_its_picker_is_closed(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let cx = open_playlist(cx, &server, &[10, 20]);
    let held_reply = server.hold_next("POST", "/playlists/p/items");
    server.fail_next(
        "POST",
        "/playlists/p/items",
        Fault::Status(412, "{}".into()),
    );

    click(cx, "anchor-track-add-0");
    click(cx, "picker-row-p");
    cx.simulate_keystrokes("escape");
    assert!(!is_shown(cx, "picker"));
    held_reply.release();

    wait_for_toast(
        cx,
        ToastKind::Error,
        "The playlist was changed elsewhere. Try again.",
    );
}

#[gpui_kit::test]
fn a_dismissed_action_leaves_the_next_dialog_alone(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let cx = open_playlist(cx, &server, &[10, 20]);
    click(cx, "playlist-More");
    finish_animations(cx);
    let held_reply = server.hold_next("GET", "/playlists/p/items");
    click(cx, "menu-PlayNext");
    wait_until(cx, |_| server.held_count() == 0);
    cx.simulate_keystrokes("escape");
    click(cx, "playlist-Edit");
    finish_animations(cx);

    held_reply.release();
    sync_account(cx);

    assert!(is_shown(cx, "playlist-dialog"));
    assert!(list_toasts(cx).is_empty());
}

#[gpui_kit::test]
fn another_item_still_works_while_the_panel_is_open(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let cx = open_playlist(cx, &server, &[10, 20]);
    let position = find(cx, "track-row-0").center();
    right_click(cx, position);
    finish_animations(cx);
    click(cx, "menu-AddToPlaylist");
    assert!(is_shown(cx, "picker"));

    click(cx, "menu-ToggleFavorite");

    wait_until(cx, |_| server.state().is_liked("tracks", 10));
}

#[gpui_kit::test]
fn playing_a_playlist_starts_at_its_first_track(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().video_ids.push(10);
    let cx = open_playlist(cx, &server, &[10, 20]);
    click(cx, "playlist-More");
    finish_animations(cx);

    click(cx, "menu-PlayNow");

    wait_for_toast(cx, ToastKind::Success, "Now playing \"Road\"");
    let track_id = cx.update(|_, cx| {
        let host = MenuHost::global(cx);
        let player = host.read(cx).player.read(cx);
        player.current_track().map(|track| track.id)
    });
    assert_eq!(track_id, Some(20));
}

fn press_escape_while_held(
    cx: &mut VisualTestContext,
    server: &FakeTidal,
    request: (&str, &str),
    button_selector: &'static str,
    failure: &str,
) {
    let (method, path) = request;
    let held_reply = server.hold_next(method, path);
    server.fail_next(method, path, Fault::Status(500, "{}".into()));
    click(cx, button_selector);
    wait_until(cx, |_| server.held_count() == 0);
    cx.simulate_keystrokes("escape");
    assert!(!is_shown(cx, button_selector));
    held_reply.release();
    wait_for_toast(cx, ToastKind::Error, failure);
}

#[gpui_kit::test]
fn every_dialog_reports_a_failure_after_it_is_closed(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let cx = open_playlist(cx, &server, &[10]);
    let folder = PlaylistFolder {
        id: "f".into(),
        name: "F".into(),
        total_number_of_items: None,
    };
    let anchor = MenuAnchor::Cursor(point(px(50.), px(50.)));

    click(cx, "playlist-Edit");
    finish_animations(cx);
    press_escape_while_held(
        cx,
        &server,
        ("PATCH", "/playlists/p"),
        "dialog-save",
        "Failed to update playlist",
    );

    cx.update(|window, cx| {
        let target = MenuTarget::Folder(folder.clone());
        MenuHost::open(target, anchor.clone(), window, cx);
    });
    finish_animations(cx);
    click(cx, "menu-CreatePlaylist");
    finish_animations(cx);
    cx.simulate_input("New");
    press_escape_while_held(
        cx,
        &server,
        ("POST", "/openapi/playlists"),
        "dialog-save",
        "Failed to create playlist",
    );

    cx.update(|window, cx| {
        let target = MenuTarget::Folder(folder.clone());
        MenuHost::open(target, anchor.clone(), window, cx);
    });
    finish_animations(cx);
    click(cx, "menu-RenameFolder");
    finish_animations(cx);
    cx.simulate_input("Renamed");
    press_escape_while_held(
        cx,
        &server,
        ("PUT", "/folders/rename"),
        "dialog-save",
        "Failed to rename folder",
    );

    click(cx, "playlist-More");
    finish_animations(cx);
    click(cx, "menu-DeletePlaylist");
    press_escape_while_held(
        cx,
        &server,
        ("DELETE", "/playlists/p"),
        "confirm-delete",
        "Failed to delete playlist",
    );
}
