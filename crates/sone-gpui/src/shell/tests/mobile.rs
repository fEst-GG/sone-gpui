use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use sone_store::OfflineCollection;
use sone_sync::{SyncMode, SyncScope};

use super::layout_class::{open_playing_layout, resize};
use super::{click, current_view, visit, Layout};
use crate::backend::AppState;
use crate::collection::test_support::wait_until;
use crate::collection::Library;
use crate::navigation::{AppView, FeedUnseen};
use crate::now_playing::Drawer;

const MOBILE_SIZE: (f32, f32) = (620., 680.);

fn open_mobile_layout(cx: &mut TestAppContext) -> (Entity<Layout>, &mut VisualTestContext) {
    let (layout, cx) = open_playing_layout(cx);
    resize(cx, MOBILE_SIZE.0, MOBILE_SIZE.1);
    (layout, cx)
}

fn make_album_view() -> AppView {
    AppView::Album {
        album_id: 3,
        title: "Album".into(),
    }
}

fn is_shown(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.debug_bounds(selector).is_some()
}

#[gpui_kit::test]
fn the_mobile_shell_trades_the_sidebar_and_player_bar_for_tabs_and_a_mini_bar(
    cx: &mut TestAppContext,
) {
    let (_layout, cx) = open_playing_layout(cx);
    for (width, height) in [MOBILE_SIZE, (380., 330.)] {
        resize(cx, width, height);

        let shown = [
            "sidebar",
            "play-pause",
            "search-bar",
            "tab-bar",
            "mini-bar",
            "header-back",
        ]
        .map(|selector| (selector, is_shown(cx, selector)));

        assert_eq!(
            shown,
            [
                ("sidebar", false),
                ("play-pause", false),
                ("search-bar", false),
                ("tab-bar", true),
                ("mini-bar", true),
                ("header-back", true),
            ],
            "at {width}x{height}"
        );
        let tab_bar = cx.debug_bounds("tab-bar").unwrap();
        let mini_bar = cx.debug_bounds("mini-bar").unwrap();
        assert_eq!(tab_bar.bottom(), gpui_kit::px(height));
        assert_eq!(mini_bar.bottom(), tab_bar.top());
    }
}

#[gpui_kit::test]
fn each_tab_opens_its_view_and_shows_as_active(cx: &mut TestAppContext) {
    let (layout, cx) = open_mobile_layout(cx);
    let cases = [
        (
            "tab-bar-explore-idle",
            "tab-bar-explore-active",
            AppView::Explore,
        ),
        (
            "tab-bar-search-idle",
            "tab-bar-search-active",
            AppView::Search {
                query: String::new(),
                tab: None,
            },
        ),
        (
            "tab-bar-library-idle",
            "tab-bar-library-active",
            AppView::Library,
        ),
        ("tab-bar-home-idle", "tab-bar-home-active", AppView::Home),
    ];
    for (idle_tab, active_tab, view) in cases {
        click(cx, idle_tab);

        assert_eq!(current_view(&layout, cx), view, "{idle_tab}");
        assert!(is_shown(cx, active_tab), "{active_tab}");
    }
}

#[gpui_kit::test]
fn the_library_tab_shows_the_library_list_without_its_size_buttons(cx: &mut TestAppContext) {
    let (_layout, cx) = open_mobile_layout(cx);

    click(cx, "tab-bar-library-idle");

    let shown = [
        "library-title",
        "library-collapse",
        "library-enlarge",
        "library-fullscreen",
    ]
    .map(|selector| (selector, is_shown(cx, selector)));
    assert_eq!(
        shown,
        [
            ("library-title", true),
            ("library-collapse", false),
            ("library-enlarge", false),
            ("library-fullscreen", false),
        ]
    );
}

#[gpui_kit::test]
fn the_active_tab_follows_the_view_a_page_was_opened_from(cx: &mut TestAppContext) {
    let (layout, cx) = open_mobile_layout(cx);
    visit(&layout, cx, &[AppView::Library, make_album_view()]);
    assert!(is_shown(cx, "tab-bar-library-active"));

    visit(&layout, cx, &[AppView::Home, make_album_view()]);
    assert!(is_shown(cx, "tab-bar-home-active"));

    click(cx, "header-back");
    click(cx, "header-back");
    assert!(is_shown(cx, "tab-bar-library-active"));
    assert_eq!(current_view(&layout, cx), make_album_view());
}

#[gpui_kit::test]
fn the_bell_on_home_opens_the_updates(cx: &mut TestAppContext) {
    let (layout, cx) = open_mobile_layout(cx);
    visit(&layout, cx, &[AppView::Home]);
    cx.update(|_, cx| {
        FeedUnseen::global(cx).update(cx, |feed_unseen, cx| feed_unseen.set_count(2, cx))
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(is_shown(cx, "feed-unseen-dot"));

    click(cx, "header-updates");

    assert_eq!(current_view(&layout, cx), AppView::Feed);
    assert!(is_shown(cx, "feed-title-Updates"));
    assert!(is_shown(cx, "tab-bar-home-active"));
    assert!(!is_shown(cx, "header-updates"));
}

#[gpui_kit::test]
fn a_click_on_the_mini_bar_opens_the_now_playing_drawer_but_its_buttons_do_not(
    cx: &mut TestAppContext,
) {
    let (layout, cx) = open_mobile_layout(cx);
    let is_drawer_open =
        |cx: &mut VisualTestContext| cx.update(|_, cx| Drawer::global(cx).read(cx).is_open());
    let is_playing = |layout: &Entity<Layout>, cx: &mut VisualTestContext| {
        layout.read_with(cx, |layout, cx| layout.player.read(cx).is_playing())
    };
    let was_playing = is_playing(&layout, cx);

    click(cx, "mini-bar-play");

    assert_ne!(is_playing(&layout, cx), was_playing);
    assert!(!is_drawer_open(cx));

    click(cx, "mini-bar-title");

    assert!(is_drawer_open(cx));
    assert!(!is_shown(cx, "drawer-title"));
    let drawer = cx.debug_bounds("now-playing-drawer").unwrap();
    let mini_bar = cx.debug_bounds("mini-bar").unwrap();
    assert_eq!(drawer.bottom(), mini_bar.top());

    resize(cx, 1600., 1000.);
    assert!(is_drawer_open(cx));
    assert!(is_shown(cx, "drawer-title"));
}

#[gpui_kit::test]
fn the_search_field_takes_focus_only_from_a_click_on_its_tab(cx: &mut TestAppContext) {
    let (layout, cx) = open_playing_layout(cx);
    let search = AppView::Search {
        query: "road".into(),
        tab: None,
    };
    visit(&layout, cx, std::slice::from_ref(&search));
    let is_shell_focused = |layout: &Entity<Layout>, cx: &mut VisualTestContext| {
        cx.update(|window, cx| layout.read(cx).focus_handle.is_focused(window))
    };

    resize(cx, MOBILE_SIZE.0, MOBILE_SIZE.1);

    assert!(is_shell_focused(&layout, cx));
    assert!(is_shown(cx, "tab-bar-search-active"));

    click(cx, "tab-bar-search-active");

    assert!(!is_shell_focused(&layout, cx));
    assert_eq!(current_view(&layout, cx), search);
    let field = cx.debug_bounds("search-bar").unwrap();
    let back_button = cx.debug_bounds("header-back").unwrap();
    assert!(field.top() > back_button.bottom());
}

fn sync_library_state(cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        let collection = AppState::global(cx).collection.clone();
        let sync = collection.sync(SyncMode::Delta, SyncScope::All);
        AppState::global(cx).block_on(sync).ok();
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

#[gpui_kit::test]
fn an_idle_download_queue_shows_no_strip_in_the_mobile_shell(cx: &mut TestAppContext) {
    let (_layout, cx) = open_mobile_layout(cx);
    cx.update(|_, cx| {
        let collection = AppState::global(cx).collection.clone();
        collection
            .enable_offline(&OfflineCollection::LovedTracks)
            .unwrap();
    });
    sync_library_state(cx);
    cx.update(|_, cx| Library::global(cx).update(cx, |library, cx| library.mark_synced(cx)));
    cx.run_until_parked();

    assert!(!is_shown(cx, "offline-status"));
}

#[gpui_kit::test]
fn being_offline_shows_one_compact_line_above_the_mini_bar(cx: &mut TestAppContext) {
    const MAX_STRIP_HEIGHT: f32 = 32.;
    let (_layout, cx) = open_mobile_layout(cx);
    cx.update(|_, cx| {
        let collection = AppState::global(cx).collection.clone();
        collection
            .enable_offline(&OfflineCollection::LovedTracks)
            .unwrap();
        AppState::global(cx).http.block("no route");
    });
    wait_until(cx, |cx| {
        sync_library_state(cx);
        is_shown(cx, "offline-status")
    });

    let strip = cx.debug_bounds("offline-status").unwrap();
    let mini_bar = cx.debug_bounds("mini-bar").unwrap();
    assert!(
        strip.size.height <= gpui_kit::px(MAX_STRIP_HEIGHT),
        "{strip:?}"
    );
    assert_eq!(strip.bottom(), mini_bar.top());
    assert!(!is_shown(cx, "remove-downloads"));
}

#[gpui_kit::test]
fn the_library_grid_cells_are_smaller_than_on_desktop(cx: &mut TestAppContext) {
    const DESKTOP_MINIMUM_CELL: f32 = 180.;
    let (_layout, cx) = open_mobile_layout(cx);
    click(cx, "tab-bar-library-idle");
    click(cx, "library-sort");
    click(cx, "view-option-Grid");

    let cell = cx.debug_bounds("sidebar-loved-tracks").unwrap();

    assert!(
        cell.size.width < gpui_kit::px(DESKTOP_MINIMUM_CELL),
        "{cell:?}"
    );
}
