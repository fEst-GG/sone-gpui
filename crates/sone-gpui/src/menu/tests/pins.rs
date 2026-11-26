use gpui_kit::{point, px, TestAppContext, VisualTestContext};
use sone_store::{FolderContents, FolderEntry, FolderItem, Playlist, ROOT_FOLDER_ID};

use super::{click, finish_animations, open_window};
use crate::collection::test_support::open_library;
use crate::collection::Library;
use crate::menu::{MediaTarget, MenuAnchor, MenuHost, MenuTarget};
use crate::navigation::PlaylistSummary;

fn open_playlist_menu(cx: &mut VisualTestContext, uuid: &str) {
    let playlist = PlaylistSummary {
        uuid: uuid.into(),
        title: "Road".into(),
        ..PlaylistSummary::default()
    };
    cx.update(|window, cx| {
        let target = MenuTarget::Media(MediaTarget::Playlist {
            playlist,
            is_user_playlist: true,
        });
        MenuHost::open(
            target,
            MenuAnchor::Cursor(point(px(100.), px(100.))),
            window,
            cx,
        );
    });
    finish_animations(cx);
}

fn is_pinned(cx: &mut VisualTestContext, key: &str) -> bool {
    cx.update(|_, cx| Library::global(cx).read(cx).is_pinned(key))
}

#[gpui_kit::test]
fn the_menu_pins_and_unpins_a_playlist_of_the_library(cx: &mut TestAppContext) {
    open_library(cx, |store| {
        let playlist = Playlist {
            uuid: "p0".into(),
            title: "Road".into(),
            ..Playlist::default()
        };
        let entry = FolderEntry {
            item: FolderItem::Playlist(playlist),
            added_at: String::new(),
        };
        let contents = FolderContents {
            folder_id: ROOT_FOLDER_ID.into(),
            entries: vec![entry],
        };
        store.replace_folders(&[contents]).unwrap();
    });
    let cx = open_window(cx, None);
    cx.update(|_, cx| Library::global(cx).update(cx, |library, cx| library.restore(cx)));
    cx.run_until_parked();

    open_playlist_menu(cx, "p0");
    click(cx, "menu-TogglePin");
    assert!(is_pinned(cx, "playlist-p0"));

    open_playlist_menu(cx, "p0");
    click(cx, "menu-TogglePin");
    assert!(!is_pinned(cx, "playlist-p0"));

    open_playlist_menu(cx, "elsewhere");
    assert!(cx.debug_bounds("menu-TogglePin").is_none());
}

#[gpui_kit::test]
fn a_context_menu_opened_in_a_window_corner_stays_inside_the_window(cx: &mut TestAppContext) {
    open_library(cx, |_| {});
    let cx = open_window(cx, None);
    let window = cx.update(|window, _| window.viewport_size());
    cx.update(|window, cx| {
        let target = MenuTarget::Media(MediaTarget::Playlist {
            playlist: PlaylistSummary::default(),
            is_user_playlist: true,
        });
        let corner = point(
            window.viewport_size().width - px(2.),
            window.viewport_size().height - px(2.),
        );
        MenuHost::open(target, MenuAnchor::Cursor(corner), window, cx);
    });
    finish_animations(cx);

    let menu = cx.debug_bounds("context-menu").unwrap();

    assert!(menu.left() >= px(0.) && menu.top() >= px(0.));
    assert!(menu.right() <= window.width && menu.bottom() <= window.height);
}
