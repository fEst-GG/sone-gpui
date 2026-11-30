use fake_tidal::{FakeFolder, FakeTidal};
use gpui_kit::base::Root;
use gpui_kit::{
    div, point, px, size, AppContext, Context, Entity, IntoElement, Modifiers, MouseButton,
    ParentElement, Render, ScrollHandle, Styled, TestAppContext, VisualTestContext, Window,
};
use sone_sync::{SyncMode, SyncScope};

use super::super::{render_sidebar, Sidebar};
use crate::appearance::DerivedTheme;
use crate::backend::AppState;
use crate::collection::test_support::{connect_library, wait_until, PLAYBACK_MANIFEST_QUERY};
use crate::collection::Library;
use crate::library::PlaylistView;
use crate::menu::{MediaTarget, MenuTarget};
use crate::navigation::{AppView, LibraryFilter, PlaylistSummary};
use crate::pages::library_all::LibraryAllView;
use crate::pages::media_card::{CardContent, MediaCard};
use crate::pages::test_support::{open_page, open_player};
use crate::pages::PageScroll;
use crate::playback::Player;
use crate::shell::render_layout;
use crate::toast::{ToastKind, Toaster};

struct Harness {
    sidebar: Entity<Sidebar>,
    playlist: Entity<PlaylistView>,
    toaster: Entity<Toaster>,
}

impl Render for Harness {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let album = MediaCard::new("album", CardContent::default())
            .width(120.)
            .selector("album-card".into())
            .menu(MenuTarget::Media(MediaTarget::Album {
                album_id: 7,
                title: "Discovery".into(),
            }));
        let content = div()
            .size_full()
            .flex()
            .flex_col()
            .child(album)
            .child(self.playlist.clone());
        div()
            .relative()
            .size_full()
            .child(render_layout(
                &theme,
                render_sidebar(&self.sidebar, window, cx),
                content.into_any_element(),
                div().h(px(90.)),
            ))
            .child(self.toaster.clone())
    }
}

fn open_window(cx: &mut TestAppContext) -> (FakeTidal, Entity<Player>, &mut VisualTestContext) {
    let server = connect_library(cx, |_| {});
    {
        let mut state = server.state();
        state.add_playlist("src", "Road", &[10, 20]);
        state.add_playlist("dst", "Dest", &[]);
        state.add_playlist("foreign", "Theirs", &[]);
        state.edit_playlist("foreign", |playlist| playlist.creator_id = 2);
        state.folders.insert(
            "f".into(),
            FakeFolder {
                name: "Trips".into(),
            },
        );
        state.album_tracks.insert(7, vec![31, 32, 33]);
    }
    let player = open_player(cx);
    sync_from_server(cx);
    let sidebar = cx.new(|cx| Sidebar::new(AppView::Home, player.clone(), cx));
    let playlist = cx.new(|cx| {
        let summary = PlaylistSummary {
            uuid: "src".into(),
            title: "Road".into(),
            ..PlaylistSummary::default()
        };
        let mut view = PlaylistView::new(summary, true, player.clone(), cx);
        view.load_tracks(cx);
        view
    });
    let harness = cx.new(|cx| Harness {
        sidebar,
        playlist,
        toaster: Toaster::global(cx),
    });
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(harness, window, cx));
    cx.simulate_resize(size(px(1200.), px(800.)));
    wait_until(cx, |cx| {
        redraw(cx);
        cx.debug_bounds("track-row-0").is_some()
            && cx.debug_bounds("sidebar-playlist-dst").is_some()
    });
    (server, player, cx)
}

fn sync_from_server(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let collection = AppState::global(cx).collection.clone();
        AppState::global(cx)
            .block_on(async move { collection.sync(SyncMode::Delta, SyncScope::All).await })
            .unwrap();
        Library::global(cx).update(cx, |library, cx| library.restore(cx));
    });
    cx.run_until_parked();
}

fn redraw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn find_center(
    cx: &mut VisualTestContext,
    selector: &'static str,
) -> gpui_kit::Point<gpui_kit::Pixels> {
    redraw(cx);
    cx.debug_bounds(selector).expect(selector).center()
}

fn drag(cx: &mut VisualTestContext, from: &'static str, to: &'static str) {
    let (start, end) = (find_center(cx, from), find_center(cx, to));
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    for step in 1..=4 {
        let position = point(
            start.x + (end.x - start.x) * (step as f32 / 4.),
            start.y + (end.y - start.y) * (step as f32 / 4.),
        );
        cx.simulate_mouse_move(position, Some(MouseButton::Left), Modifiers::default());
    }
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    redraw(cx);
}

fn list_toasts(cx: &mut VisualTestContext) -> Vec<(ToastKind, String)> {
    cx.update(|_, cx| Toaster::global(cx).read(cx).messages())
}

fn wait_for_toast(cx: &mut VisualTestContext, kind: ToastKind, message: &str) {
    wait_until(cx, |cx| {
        list_toasts(cx).contains(&(kind, message.to_string()))
    });
}

fn list_items(server: &FakeTidal, uuid: &str) -> Vec<u64> {
    server.state().playlists[uuid].items.clone()
}

#[gpui_kit::test]
fn a_track_row_dropped_on_an_own_playlist_is_added_to_it(cx: &mut TestAppContext) {
    let (server, _, cx) = open_window(cx);

    drag(cx, "track-row-0", "sidebar-playlist-dst");

    wait_for_toast(cx, ToastKind::Success, "Added to \"Dest\"");
    assert_eq!(list_items(&server, "dst"), [10]);
}

#[gpui_kit::test]
fn an_album_card_dropped_on_an_own_playlist_adds_every_track(cx: &mut TestAppContext) {
    let (server, _, cx) = open_window(cx);

    drag(cx, "album-card", "sidebar-playlist-dst");

    wait_for_toast(cx, ToastKind::Success, "Added 3 tracks to \"Dest\"");
    assert_eq!(list_items(&server, "dst"), [31, 32, 33]);
}

#[gpui_kit::test]
fn a_track_already_in_the_playlist_offers_to_add_it_again(cx: &mut TestAppContext) {
    let (server, _, cx) = open_window(cx);

    drag(cx, "track-row-0", "sidebar-playlist-src");

    wait_for_toast(cx, ToastKind::Info, "Already in \"Road\"");
    assert_eq!(list_items(&server, "src"), [10, 20]);
}

#[gpui_kit::test]
fn drops_on_foreign_playlists_and_folders_change_nothing(cx: &mut TestAppContext) {
    let (server, _, cx) = open_window(cx);

    for target in ["sidebar-playlist-foreign", "sidebar-folder-f"] {
        drag(cx, "track-row-0", target);
        drag(cx, "album-card", target);
    }

    assert!(list_toasts(cx).is_empty());
    assert_eq!(list_items(&server, "foreign"), Vec::<u64>::new());
    assert_eq!(list_items(&server, "dst"), Vec::<u64>::new());
}

#[gpui_kit::test]
fn a_click_without_movement_still_plays_the_track(cx: &mut TestAppContext) {
    let (server, player, cx) = open_window(cx);
    let _held_stream = server.hold_next("GET", PLAYBACK_MANIFEST_QUERY);

    redraw(cx);
    let position = cx.debug_bounds("track-row-0").unwrap().origin + point(px(20.), px(30.));
    cx.simulate_click(position, Modifiers::default());

    wait_until(cx, |cx| {
        player.read_with(cx, |player, _| player.current_track().map(|track| track.id)) == Some(10)
    });
    assert!(list_toasts(cx).is_empty());
    assert_eq!(list_items(&server, "dst"), Vec::<u64>::new());
}

#[gpui_kit::test]
fn a_pinned_own_playlist_still_accepts_drops(cx: &mut TestAppContext) {
    let (server, _, cx) = open_window(cx);
    cx.update(|_, cx| {
        Library::global(cx).update(cx, |library, cx| library.toggle_pin("playlist-dst", cx))
    });
    cx.run_until_parked();

    drag(cx, "track-row-0", "sidebar-playlist-dst");

    wait_for_toast(cx, ToastKind::Success, "Added to \"Dest\"");
    assert_eq!(list_items(&server, "dst"), [10]);
}

struct LibraryPage {
    page: Entity<LibraryAllView>,
}

impl Render for LibraryPage {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let album = MediaCard::new("album", CardContent::default())
            .width(120.)
            .selector("album-card".into())
            .menu(MenuTarget::Media(MediaTarget::Album {
                album_id: 7,
                title: "Discovery".into(),
            }));
        div().size_full().child(album).child(self.page.clone())
    }
}

#[gpui_kit::test]
fn a_card_of_the_library_page_accepts_drops_on_own_playlists(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().add_playlist("dst", "Dest", &[]);
    server.state().album_tracks.insert(7, vec![31, 32]);
    let player = open_player(cx);
    sync_from_server(cx);
    let page = cx.new(|cx| {
        LibraryAllView::new(
            LibraryFilter::Playlists,
            None,
            player,
            PageScroll(ScrollHandle::new()),
            cx,
        )
    });
    let view = cx.new(|_| LibraryPage { page });
    let cx = open_page(cx, view.into());
    wait_until(cx, |cx| {
        redraw(cx);
        cx.debug_bounds("library-all-0").is_some()
    });

    drag(cx, "album-card", "library-all-0");

    wait_for_toast(cx, ToastKind::Success, "Added 2 tracks to \"Dest\"");
    assert_eq!(list_items(&server, "dst"), [31, 32]);
}
