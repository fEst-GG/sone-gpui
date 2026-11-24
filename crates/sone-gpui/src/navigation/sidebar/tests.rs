use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::base::Root;
use gpui_kit::{
    div, point, px, size, AppContext, Context, Entity, IntoElement, Modifiers, ParentElement,
    Render, ScrollDelta, ScrollEvent, Styled, TestAppContext, VisualTestContext, Window,
};
use serde_json::json;
use sone_store::{
    Favorite, FolderContents, FolderEntry, FolderItem, LibraryStore, Playlist, ROOT_FOLDER_ID,
};
use tidal_client::tidal_api::FavoriteKind;

use super::Sidebar;
use crate::appearance::DerivedTheme;
use crate::collection::test_support::{open_library, sync_library};
use crate::navigation::{AppView, LibraryFilter, ViewSelected};
use crate::shell::{render_layout, render_page_area};

const PLAYLIST_COUNT: usize = 60;

struct Harness {
    sidebar: Entity<Sidebar>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        div().size_full().child(render_layout(
            &theme,
            self.sidebar.clone(),
            render_page_area(div()),
            div().h(px(90.)),
        ))
    }
}

fn store_playlists(store: &LibraryStore, titles: &[String]) {
    let entries = titles
        .iter()
        .enumerate()
        .map(|(index, title)| FolderEntry {
            item: FolderItem::Playlist(Playlist {
                uuid: format!("p{index}"),
                title: title.clone(),
                number_of_tracks: Some(1),
                creator_id: Some(1),
                ..Playlist::default()
            }),
            added_at: String::new(),
        })
        .collect();
    store
        .replace_folders(&[FolderContents {
            folder_id: ROOT_FOLDER_ID.into(),
            entries,
        }])
        .unwrap();
}

fn open_sidebar(
    cx: &mut TestAppContext,
    fill: impl FnOnce(&LibraryStore),
) -> (Entity<Sidebar>, &mut VisualTestContext) {
    open_library(cx, fill);
    let sidebar = cx.new(|cx| Sidebar::new(AppView::Home, cx));
    let harness = cx.new(|_| Harness {
        sidebar: sidebar.clone(),
    });
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(harness, window, cx));
    cx.simulate_resize(size(px(1200.), px(800.)));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    (sidebar, cx)
}

#[gpui_kit::test]
fn a_wheel_over_the_library_scrolls_the_sidebar(cx: &mut TestAppContext) {
    let titles: Vec<String> = (0..PLAYLIST_COUNT)
        .map(|index| format!("Playlist {index}"))
        .collect();
    let (sidebar, cx) = open_sidebar(cx, |store| store_playlists(store, &titles));
    let initial_bounds = cx.debug_bounds("sidebar-playlist-p40").unwrap();

    cx.simulate_event(ScrollEvent {
        position: point(px(140.), px(400.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(-600.))),
        ..Default::default()
    });
    sidebar.update(cx, |_, cx| cx.notify());
    cx.update(|window, cx| window.draw(cx).clear(cx));

    let scrolled_bounds = cx.debug_bounds("sidebar-playlist-p40").unwrap();
    assert!(
        scrolled_bounds.origin.y < initial_bounds.origin.y,
        "the library list did not scroll: {initial_bounds:?} -> {scrolled_bounds:?}"
    );
}

#[gpui_kit::test]
fn playlists_changed_elsewhere_appear_and_disappear(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |store| {
        store_playlists(store, &["A".into(), "B".into()])
    });
    assert!(cx.debug_bounds("sidebar-playlist-p1").is_some());

    sync_library(cx, |store| store_playlists(store, &["A".into()]));
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert!(cx.debug_bounds("sidebar-playlist-p0").is_some());
    assert!(cx.debug_bounds("sidebar-playlist-p1").is_none());
}

#[gpui_kit::test]
fn the_pills_list_the_favorites_of_their_kind(cx: &mut TestAppContext) {
    let (sidebar, cx) = open_sidebar(cx, |store| {
        store_playlists(store, &["A".into()]);
        for (kind, item) in [
            (FavoriteKind::Album, json!({ "title": "Album" })),
            (FavoriteKind::Artist, json!({ "name": "Artist" })),
            (FavoriteKind::Mix, json!({ "title": "Mix" })),
        ] {
            let favorite = Favorite {
                id: "7".into(),
                added_at: "2026".into(),
                item,
            };
            store.upsert_favorites(kind, &[favorite]).unwrap();
        }
    });
    let views = Rc::new(RefCell::new(Vec::new()));
    let _subscription = cx.update(|_, cx| {
        let views = views.clone();
        cx.subscribe(&sidebar, move |_, ViewSelected(view), _| {
            views.borrow_mut().push(view.title().to_string());
        })
    });

    for (filter, selector) in [
        (LibraryFilter::Albums, "sidebar-album-7"),
        (LibraryFilter::Artists, "sidebar-artist-7"),
        (LibraryFilter::Mixes, "sidebar-mix-7"),
    ] {
        sidebar.update(cx, |sidebar, cx| {
            sidebar.active_filter = filter;
            cx.notify();
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let row = cx.debug_bounds(selector).expect(selector);
        cx.simulate_click(row.center(), Modifiers::default());
    }

    assert_eq!(*views.borrow(), ["Album", "Artist", "Mix"]);
}
