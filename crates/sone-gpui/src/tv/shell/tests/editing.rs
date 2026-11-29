use fake_tidal::{FakeFolder, FakeTidal};
use gpui_kit::{point, px, Entity, TestAppContext, VisualTestContext};
use sone_sync::{SyncMode, SyncScope};

use super::{open_tv, press, read_focus, serve_album_tracks, wait_for};
use crate::backend::AppState;
use crate::collection::test_support::wait_until;
use crate::collection::Library;
use crate::menu::{MenuAnchor, MenuHost, MenuTarget};
use crate::navigation::{AppView, PlaylistFolder, PlaylistSummary};
use crate::pages::CurrentUser;
use crate::tv::TvShell;

fn open_synced_tv(cx: &mut TestAppContext) -> (FakeTidal, Entity<TvShell>, &mut VisualTestContext) {
    let server = serve_album_tracks(cx);
    {
        let mut state = server.state();
        state.add_playlist("p", "Road", &[1, 2]);
        state.add_playlist("q", "Theirs", &[1, 2]);
        state.edit_playlist("q", |playlist| playlist.creator_id = 2);
        state
            .folders
            .insert("f".into(), FakeFolder { name: "Mix".into() });
    }
    cx.update(|cx| cx.set_global(CurrentUser(Some(1))));
    let (shell, _, cx) = open_tv(cx, vec![]);
    cx.update(|_, cx| {
        let collection = AppState::global(cx).collection.clone();
        AppState::global(cx)
            .block_on(async move { collection.sync(SyncMode::Delta, SyncScope::All).await })
            .unwrap();
        Library::global(cx).update(cx, |library, cx| library.restore(cx));
        MenuHost::global(cx).update(cx, |host, _| host.set_dialog_handed_off(true));
    });
    cx.run_until_parked();
    (server, shell, cx)
}

fn open_playlist(shell: &Entity<TvShell>, uuid: &str, cx: &mut VisualTestContext) {
    let view = AppView::Playlist {
        playlist: PlaylistSummary {
            uuid: uuid.into(),
            title: "Road".into(),
            ..PlaylistSummary::default()
        },
        is_user_playlist: true,
    };
    shell.update(cx, |shell, cx| shell.open(view, cx));
    wait_for(cx, "tv-track-1");
}

fn focus(shell: &Entity<TvShell>, id: &'static str, cx: &mut VisualTestContext) {
    shell.update(cx, |shell, _| shell.ring.focus(Some(id.into())));
    press(cx, "");
}

#[gpui_kit::test]
fn an_own_playlist_is_renamed_from_its_list(cx: &mut TestAppContext) {
    let (server, shell, cx) = open_synced_tv(cx);
    open_playlist(&shell, "p", cx);

    focus(&shell, "tv-list-rename", cx);
    press(cx, "enter");
    wait_for(cx, "tv-prompt");
    press(cx, "s->s");
    focus(&shell, "tv-prompt-confirm", cx);
    press(cx, "enter");

    wait_until(cx, |_| server.state().playlists["p"].title == "Roads");
}

#[gpui_kit::test]
fn a_deleted_playlist_leaves_its_list(cx: &mut TestAppContext) {
    let (server, shell, cx) = open_synced_tv(cx);
    open_playlist(&shell, "p", cx);

    focus(&shell, "tv-list-delete", cx);
    press(cx, "enter");
    wait_for(cx, "tv-prompt-cancel");
    press(cx, "left enter");

    wait_until(cx, |_| !server.state().playlists.contains_key("p"));
    wait_until(cx, |cx| {
        press(cx, "");
        cx.debug_bounds("tv-list-title").is_none()
    });
    assert!(shell.read_with(cx, |shell, _| shell.stack.is_empty()));
}

#[gpui_kit::test]
fn another_users_playlist_offers_no_editing(cx: &mut TestAppContext) {
    let (_server, shell, cx) = open_synced_tv(cx);
    let is_in_library = cx.update(|_, cx| {
        let library = Library::global(cx).read(cx);
        library
            .list_own_playlists(None)
            .iter()
            .any(|playlist| playlist.uuid == "q")
    });
    assert!(is_in_library);

    open_playlist(&shell, "q", cx);

    assert!(cx.debug_bounds("tv-list-rename").is_none());
    assert!(cx.debug_bounds("tv-list-delete").is_none());
}

#[gpui_kit::test]
fn a_folder_is_renamed_with_a_tv_prompt(cx: &mut TestAppContext) {
    let (server, shell, cx) = open_synced_tv(cx);
    let folder = PlaylistFolder {
        id: "f".into(),
        name: "Mix".into(),
        total_number_of_items: None,
    };
    cx.update(|window, cx| {
        let anchor = MenuAnchor::Cursor(point(px(300.), px(300.)));
        MenuHost::open(MenuTarget::Folder(folder), anchor, window, cx);
    });
    press(cx, "");

    press(cx, "down down enter");
    wait_for(cx, "tv-prompt");
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-key-a"));
    focus(&shell, "tv-prompt-confirm", cx);
    press(cx, "enter");
    assert!(server.requests_to("PUT", "rename").is_empty());
    focus(&shell, "tv-key-a", cx);
    press(cx, "e->e s->s");
    focus(&shell, "tv-prompt-confirm", cx);
    press(cx, "enter");

    wait_until(cx, |_| server.state().folders["f"].name == "Mixes");
}
