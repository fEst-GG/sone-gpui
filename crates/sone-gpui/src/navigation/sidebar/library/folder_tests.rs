use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::{Modifiers, TestAppContext, VisualTestContext};
use sone_store::{
    Folder, FolderContents, FolderEntry, FolderItem, LibraryStore, Playlist, ROOT_FOLDER_ID,
};

use super::super::tests::open_sidebar;
use crate::collection::test_support::sync_library;
use crate::navigation::ViewSelected;

fn playlist_entry(uuid: &str) -> FolderEntry {
    let playlist = Playlist {
        uuid: uuid.into(),
        title: uuid.into(),
        creator_id: Some(1),
        ..Playlist::default()
    };
    FolderEntry {
        item: FolderItem::Playlist(playlist),
        added_at: String::new(),
    }
}

fn store_folder(store: &LibraryStore, has_folder: bool) {
    let folder = Folder {
        id: "f1".into(),
        name: "Trips".into(),
        number_of_items: 1,
        ..Folder::default()
    };
    let mut root = vec![playlist_entry("root-list")];
    let mut contents = Vec::new();
    if has_folder {
        let entry = FolderEntry {
            item: FolderItem::Folder(folder),
            added_at: String::new(),
        };
        root.push(entry);
        contents.push(FolderContents {
            folder_id: "f1".into(),
            entries: vec![playlist_entry("nested-list")],
        });
    }
    contents.push(FolderContents {
        folder_id: ROOT_FOLDER_ID.into(),
        entries: root,
    });
    store.replace_folders(&contents).unwrap();
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.simulate_click(bounds.center(), Modifiers::default());
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

#[gpui_kit::test]
fn a_folder_opens_in_the_list_and_the_back_button_leaves_it(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |store| store_folder(store, true));
    assert!(cx.debug_bounds("sidebar-playlist-nested-list").is_none());

    click(cx, "sidebar-folder-f1");

    assert!(cx.debug_bounds("sidebar-playlist-nested-list").is_some());
    assert!(cx.debug_bounds("sidebar-playlist-root-list").is_none());
    assert!(cx.debug_bounds("sidebar-loved-tracks").is_none());
    assert!(cx.debug_bounds("library-chip-playlists").is_none());
    assert!(cx.debug_bounds("library-search").is_some());

    click(cx, "library-back");

    assert!(cx.debug_bounds("sidebar-playlist-root-list").is_some());
    assert!(cx.debug_bounds("sidebar-playlist-nested-list").is_none());
    assert!(cx.debug_bounds("library-chip-playlists").is_some());
}

#[gpui_kit::test]
fn the_folder_title_opens_the_folder_page(cx: &mut TestAppContext) {
    let (sidebar, cx) = open_sidebar(cx, |store| store_folder(store, true));
    let views = Rc::new(RefCell::new(Vec::new()));
    let _subscription = cx.update(|_, cx| {
        let views = views.clone();
        cx.subscribe(&sidebar, move |_, ViewSelected(view), _| {
            views.borrow_mut().push(view.title().to_string());
        })
    });
    click(cx, "sidebar-folder-f1");
    assert!(views.borrow().is_empty());

    click(cx, "library-title");

    assert_eq!(*views.borrow(), ["Trips"]);
}

#[gpui_kit::test]
fn a_folder_deleted_elsewhere_closes_it(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |store| store_folder(store, true));
    click(cx, "sidebar-folder-f1");

    sync_library(cx, |store| store_folder(store, false));
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert!(cx.debug_bounds("sidebar-playlist-root-list").is_some());
    assert!(cx.debug_bounds("library-back").is_none());
}

#[gpui_kit::test]
fn a_renamed_folder_shows_its_new_name(cx: &mut TestAppContext) {
    let (sidebar, cx) = open_sidebar(cx, |store| store_folder(store, true));
    let views = Rc::new(RefCell::new(Vec::new()));
    let _subscription = cx.update(|_, cx| {
        let views = views.clone();
        cx.subscribe(&sidebar, move |_, ViewSelected(view), _| {
            views.borrow_mut().push(view.title().to_string());
        })
    });
    click(cx, "sidebar-folder-f1");

    sync_library(cx, |store| {
        store.rename_folder("f1", "Journeys").unwrap();
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    click(cx, "library-title");

    assert_eq!(*views.borrow(), ["Journeys"]);
}

#[gpui_kit::test]
fn a_folder_cover_has_no_play_overlay(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |store| store_folder(store, true));

    assert!(cx
        .debug_bounds("sidebar-playlist-root-list-cover-play")
        .is_some());
    assert!(cx.debug_bounds("sidebar-folder-f1-cover").is_some());
    assert!(cx.debug_bounds("sidebar-folder-f1-cover-play").is_none());
}
