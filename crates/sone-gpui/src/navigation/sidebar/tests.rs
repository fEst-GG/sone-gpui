use std::time::Duration;

use gpui_kit::base::Root;
use gpui_kit::{
    div, point, px, size, AppContext, Context, Entity, IntoElement, Modifiers, ParentElement,
    Render, ScrollDelta, ScrollEvent, Styled, TestAppContext, VisualTestContext, Window,
};
use serde_json::json;
use sone_store::{FolderContents, FolderEntry, FolderItem, LibraryStore, Playlist, ROOT_FOLDER_ID};

use tidal_client::settings::MotionSettings;

use super::{render_sidebar, Sidebar};
use crate::animation::Motion;
use crate::appearance::DerivedTheme;
use crate::collection::test_support::{open_library, sync_library};
use crate::collection::Library;
use crate::navigation::{AppView, FeedUnseen};
use crate::playback::Player;
use crate::shell::render_layout;
use crate::window_layout::AdaptiveLayout;

const PLAYLIST_COUNT: usize = 60;

pub(super) struct Harness {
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

pub(crate) fn store_playlists(store: &LibraryStore, titles: &[String]) {
    let playlists: Vec<(String, u64)> = titles.iter().map(|title| (title.clone(), 1)).collect();
    store_playlists_by(store, &playlists);
}

pub(super) fn store_playlists_by(store: &LibraryStore, playlists: &[(String, u64)]) {
    let entries = playlists
        .iter()
        .enumerate()
        .map(|(index, (title, creator_id))| FolderEntry {
            item: FolderItem::Playlist(Playlist {
                uuid: format!("p{index}"),
                title: title.clone(),
                number_of_tracks: Some(1),
                creator_id: Some(*creator_id),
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

pub(super) fn open_sidebar(
    cx: &mut TestAppContext,
    fill: impl FnOnce(&LibraryStore),
) -> (Entity<Sidebar>, &mut VisualTestContext) {
    open_library(cx, fill);
    show_sidebar(cx)
}

pub(super) fn make_player(cx: &mut TestAppContext) -> Entity<Player> {
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx))
}

pub(super) fn show_sidebar(cx: &mut TestAppContext) -> (Entity<Sidebar>, &mut VisualTestContext) {
    let player = make_player(cx);
    show_sidebar_with(cx, player)
}

pub(super) fn show_sidebar_with(
    cx: &mut TestAppContext,
    player: Entity<Player>,
) -> (Entity<Sidebar>, &mut VisualTestContext) {
    let sidebar = cx.new(|cx| Sidebar::new(AppView::Home, player, cx));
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
    let initial_bounds = cx.debug_bounds("sidebar-playlist-p5").unwrap();

    cx.simulate_event(ScrollEvent {
        position: point(px(140.), px(400.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(-120.))),
        ..Default::default()
    });
    sidebar.update(cx, |_, cx| cx.notify());
    cx.update(|window, cx| window.draw(cx).clear(cx));

    let scrolled_bounds = cx.debug_bounds("sidebar-playlist-p5").unwrap();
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

pub(super) fn measure_sidebar_width(cx: &mut VisualTestContext) -> f32 {
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.debug_bounds("sidebar")
        .map(|bounds| f32::from(bounds.size.width))
        .expect("the home button")
}

#[gpui_kit::test]
fn the_library_button_collapses_the_sidebar_over_300_ms_and_remembers_it(cx: &mut TestAppContext) {
    let (sidebar, cx) = open_sidebar(cx, |_| {});
    assert_eq!(measure_sidebar_width(cx), 280.);

    let toggle = cx.debug_bounds("library-collapse").expect("library toggle");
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
    let player = make_player(cx);
    let restored_sidebar = cx.new(|cx| Sidebar::new(AppView::Home, player, cx));
    cx.run_until_parked();
    assert!(restored_sidebar.read_with(cx, |sidebar, _| sidebar.is_collapsed));
    drop(sidebar);
}

#[gpui_kit::test]
fn a_second_toggle_turns_the_sidebar_around_where_it_is(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |_| {});
    let toggle = cx.debug_bounds("library-collapse").unwrap().center();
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
    let toggle = cx.debug_bounds("library-collapse").unwrap().center();

    cx.simulate_click(toggle, Modifiers::default());

    assert_eq!(measure_sidebar_width(cx), 60.);
}

#[gpui_kit::test]
fn the_collapse_follows_the_motion_duration(cx: &mut TestAppContext) {
    cx.update(|cx| Motion::apply(build_settings(500), cx));
    let (_, cx) = open_sidebar(cx, |_| {});
    let toggle = cx.debug_bounds("library-collapse").unwrap().center();

    cx.simulate_click(toggle, Modifiers::default());
    cx.executor().advance_clock(Duration::from_millis(400));
    let width = measure_sidebar_width(cx);
    assert!(width > 60. && width < 280., "{width}");

    cx.executor().advance_clock(Duration::from_millis(400));
    assert_eq!(measure_sidebar_width(cx), 60.);
}

#[gpui_kit::test]
fn the_sidebar_collapses_at_once_at_zero_duration(cx: &mut TestAppContext) {
    cx.update(|cx| Motion::apply(build_settings(0), cx));
    let (_, cx) = open_sidebar(cx, |_| {});
    let toggle = cx.debug_bounds("library-collapse").unwrap().center();

    cx.simulate_click(toggle, Modifiers::default());

    assert_eq!(measure_sidebar_width(cx), 60.);
}

fn build_settings(duration_ms: u32) -> MotionSettings {
    MotionSettings {
        duration_ms,
        ..MotionSettings::default()
    }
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
fn an_unsynced_library_shows_five_rows_one_pixel_apart(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |_| {});

    let first = cx.debug_bounds("sidebar-skeleton-0").unwrap();
    let second = cx.debug_bounds("sidebar-skeleton-1").unwrap();

    assert_eq!(second.origin.y - first.origin.y, first.size.height + px(1.));
    assert!(cx.debug_bounds("sidebar-skeleton-4").is_some());
    assert!(cx.debug_bounds("sidebar-skeleton-5").is_none());
}

#[gpui_kit::test]
fn a_sidebar_built_in_a_short_window_starts_compact(cx: &mut TestAppContext) {
    open_library(cx, |_| {});
    cx.update(|cx| {
        AdaptiveLayout::global(cx).update(cx, |layout, cx| {
            layout.apply_viewport_size(size(px(1240.), px(380.)), cx)
        })
    });
    let player = make_player(cx);
    let sidebar = cx.new(|cx| Sidebar::new(AppView::Home, player, cx));

    assert!(sidebar.read_with(cx, |sidebar, cx| sidebar.panel().read(cx).is_compact()));
}

#[gpui_kit::test]
fn a_wheel_over_the_compact_chips_scrolls_them_sideways(cx: &mut TestAppContext) {
    let (sidebar, cx) = open_sidebar(cx, |_| {});
    sidebar.update(cx, |sidebar, cx| {
        sidebar
            .panel()
            .update(cx, |panel, cx| panel.set_compact(true, cx))
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let chips = cx.debug_bounds("library-chips").unwrap();
    let initial_x = cx.debug_bounds("library-chip-downloaded").unwrap().origin.x;

    cx.simulate_event(ScrollEvent {
        position: chips.center(),
        delta: ScrollDelta::Pixels(point(px(0.), px(-120.))),
        ..Default::default()
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));

    let scrolled_x = cx.debug_bounds("library-chip-downloaded").unwrap().origin.x;
    assert!(scrolled_x < initial_x, "{initial_x:?} -> {scrolled_x:?}");
}
