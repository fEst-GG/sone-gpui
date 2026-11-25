use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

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

use super::{render_sidebar, Sidebar};
use crate::appearance::DerivedTheme;
use crate::collection::test_support::{open_library, sync_library};
use crate::collection::Library;
use crate::navigation::{AppView, FeedUnseen, LibraryFilter, ViewSelected};
use crate::shell::render_layout;

const PLAYLIST_COUNT: usize = 60;

struct Harness {
    sidebar: Entity<Sidebar>,
}

impl Render for Harness {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        div().size_full().child(render_layout(
            &theme,
            render_sidebar(&self.sidebar, window, cx),
            div().flex_1().into_any_element(),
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

fn measure_sidebar_width(cx: &mut VisualTestContext) -> f32 {
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.debug_bounds("sidebar")
        .map(|bounds| f32::from(bounds.size.width))
        .expect("the home button")
}

#[gpui_kit::test]
fn the_library_button_collapses_the_sidebar_over_300_ms_and_remembers_it(cx: &mut TestAppContext) {
    let (sidebar, cx) = open_sidebar(cx, |_| {});
    assert_eq!(measure_sidebar_width(cx), 280.);

    let toggle = cx.debug_bounds("library-toggle").expect("library toggle");
    cx.simulate_click(toggle.center(), Modifiers::default());
    cx.executor().advance_clock(Duration::from_millis(150));
    let halfway = measure_sidebar_width(cx);
    assert!(halfway < 280. && halfway > 60., "halfway width {halfway}");
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    assert_eq!(measure_sidebar_width(cx), 60.);

    cx.update(|_, cx| {
        let collection = Library::global(cx).read(cx).collection().clone();
        let stored_value = collection.store().preference("sidebar-collapsed").unwrap();
        assert_eq!(stored_value, Some(json!(true)));
    });
    let restored_sidebar = cx.new(|cx| Sidebar::new(AppView::Home, cx));
    cx.run_until_parked();
    assert!(restored_sidebar.read_with(cx, |sidebar, _| sidebar.is_collapsed));
    drop(sidebar);
}

#[gpui_kit::test]
fn a_second_toggle_turns_the_sidebar_around_where_it_is(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |_| {});
    let toggle = cx.debug_bounds("library-toggle").unwrap().center();
    cx.simulate_click(toggle, Modifiers::default());
    cx.executor().advance_clock(Duration::from_millis(150));
    let halfway = measure_sidebar_width(cx);

    cx.simulate_click(point(px(30.), toggle.y), Modifiers::default());
    assert_eq!(measure_sidebar_width(cx), halfway);
    cx.executor().advance_clock(Duration::from_millis(350));
    assert_eq!(measure_sidebar_width(cx), 280.);
}

#[gpui_kit::test]
fn the_sidebar_collapses_at_once_with_reduced_motion(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let (_, cx) = open_sidebar(cx, |_| {});
    let toggle = cx.debug_bounds("library-toggle").unwrap().center();

    cx.simulate_click(toggle, Modifiers::default());

    assert_eq!(measure_sidebar_width(cx), 60.);
}

#[gpui_kit::test]
fn the_feed_shows_a_dot_while_it_has_unseen_activity(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |_| {});
    assert!(cx.debug_bounds("feed-unseen-dot").is_none());

    cx.update(|_, cx| {
        FeedUnseen::global(cx).update(cx, |feed_unseen, cx| feed_unseen.set_count(3, cx));
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("feed-unseen-dot").is_some());

    cx.update(|_, cx| {
        FeedUnseen::global(cx).update(cx, |feed_unseen, cx| feed_unseen.mark_seen(cx));
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("feed-unseen-dot").is_none());
}

#[gpui_kit::test]
fn the_sort_dropdown_reorders_the_playlists_and_remembers_the_order(cx: &mut TestAppContext) {
    let titles: Vec<String> = ["b-two", "a-one", "c-three"].map(String::from).to_vec();
    let (_, cx) = open_sidebar(cx, |store| store_playlists(store, &titles));
    cx.run_until_parked();
    let top = |cx: &mut VisualTestContext, selector: &'static str| {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        f32::from(cx.debug_bounds(selector).expect(selector).origin.y)
    };

    let dropdown = cx.debug_bounds("library-sort").expect("sort button");
    cx.simulate_click(dropdown.center(), Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let option = cx.debug_bounds("sort-option-NAME").expect("name option");
    cx.simulate_click(option.center(), Modifiers::default());
    cx.run_until_parked();

    assert!(top(cx, "sidebar-playlist-p1") < top(cx, "sidebar-playlist-p0"));
    assert!(top(cx, "sidebar-playlist-p0") < top(cx, "sidebar-playlist-p2"));
    cx.update(|_, cx| {
        let collection = Library::global(cx).read(cx).collection().clone();
        let stored_value = collection
            .store()
            .preference("library-sort-playlists")
            .unwrap();
        assert_eq!(
            stored_value,
            Some(json!({ "order": "NAME", "direction": "ASC" }))
        );
    });
}

#[gpui_kit::test]
fn an_unsynced_library_shows_five_rows_one_pixel_apart(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |_| {});

    let first = cx.debug_bounds("sidebar-skeleton-0").unwrap();
    let second = cx.debug_bounds("sidebar-skeleton-1").unwrap();

    assert_eq!(second.origin.y - first.origin.y, first.size.height + px(1.));
    assert!(cx.debug_bounds("sidebar-skeleton-4").is_some());
    assert!(cx.debug_bounds("sidebar-skeleton-5").is_none());
}
