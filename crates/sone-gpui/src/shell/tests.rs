mod class_motion;
mod class_scenes;
mod class_switch;
mod class_width;
mod deep_link;
mod layout_class;
mod mobile;
mod mobile_player;
mod other_device;
mod scroll;
mod short_sidebar;
mod short_window;
mod source_focus;
mod tiny;
mod view_cache;

use std::time::Duration;

use gpui_kit::base::Root;
use gpui_kit::{
    point, px, size, AppContext, Entity, Modifiers, MouseButton, MouseUpEvent, NavigationDirection,
    ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext,
};

use super::Layout;
use crate::allocator::is_trim_pending;
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::artwork::ArtworkCache;
use crate::collection::test_support::{connect_library, open_library};
use crate::navigation::{AppView, ProfilePlaylistSummary};
use crate::playback::Player;

pub(super) fn open_layout(cx: &mut TestAppContext) -> (Entity<Layout>, &mut VisualTestContext) {
    open_library(cx, |_| {});
    build_layout(cx)
}

fn build_layout(cx: &mut TestAppContext) -> (Entity<Layout>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_theme(DEFAULT_THEME, cx);
        cx.set_global(ArtworkCache::default());
    });
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    let layout = cx.new(|cx| Layout::without_network(player, cx));
    let layout_view = layout.clone();
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(layout_view, window, cx));
    cx.simulate_resize(size(px(1200.), px(800.)));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    (layout, cx)
}

pub(super) fn first_view() -> AppView {
    AppView::ProfilePlaylists {
        playlists: Vec::new(),
        profile_name: "First".into(),
    }
}

pub(super) fn make_second_view() -> AppView {
    AppView::ProfilePlaylists {
        playlists: Vec::new(),
        profile_name: "Second".into(),
    }
}

pub(super) fn current_view(layout: &Entity<Layout>, cx: &VisualTestContext) -> AppView {
    layout.read_with(cx, |layout, _| layout.current_view().clone())
}

pub(super) fn visit(layout: &Entity<Layout>, cx: &mut VisualTestContext, views: &[AppView]) {
    for view in views {
        layout.update(cx, |layout, cx| layout.navigate(view.clone(), cx));
    }
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).unwrap();
    cx.simulate_click(bounds.center(), Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

#[gpui_kit::test]
fn leaving_a_view_asks_for_a_trim(cx: &mut TestAppContext) {
    let (layout, cx) = open_layout(cx);
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    assert!(!cx.update(|_, cx| is_trim_pending(cx)));

    visit(&layout, cx, &[first_view()]);

    assert!(cx.update(|_, cx| is_trim_pending(cx)));
}

#[gpui_kit::test]
fn the_header_buttons_walk_back_and_forward_through_visited_views(cx: &mut TestAppContext) {
    let (layout, cx) = open_layout(cx);
    visit(&layout, cx, &[first_view(), make_second_view()]);
    assert_eq!(current_view(&layout, cx), make_second_view());

    click(cx, "header-back");
    assert_eq!(current_view(&layout, cx), first_view());
    click(cx, "header-back");
    assert_eq!(current_view(&layout, cx), AppView::NotFound);
    click(cx, "header-forward");
    assert_eq!(current_view(&layout, cx), first_view());
}

#[gpui_kit::test]
fn the_mouse_back_and_forward_buttons_navigate_like_the_header_buttons(cx: &mut TestAppContext) {
    let (layout, cx) = open_layout(cx);
    visit(&layout, cx, &[first_view()]);
    let position = cx.debug_bounds("header-back").unwrap().center();
    let release = |direction| MouseUpEvent {
        button: MouseButton::Navigate(direction),
        position,
        modifiers: Modifiers::default(),
        click_count: 1,
    };

    cx.simulate_event(release(NavigationDirection::Back));
    assert_eq!(current_view(&layout, cx), AppView::NotFound);
    cx.simulate_event(release(NavigationDirection::Forward));
    assert_eq!(current_view(&layout, cx), first_view());
}

#[gpui_kit::test]
fn navigating_after_going_back_drops_the_forward_views(cx: &mut TestAppContext) {
    let (layout, cx) = open_layout(cx);
    visit(&layout, cx, &[first_view()]);
    click(cx, "header-back");
    visit(&layout, cx, &[make_second_view()]);

    click(cx, "header-forward");

    assert_eq!(current_view(&layout, cx), make_second_view());
}

#[gpui_kit::test]
fn a_track_focus_is_not_replayed_when_the_album_is_revisited(cx: &mut TestAppContext) {
    let (layout, cx) = open_layout(cx);
    let album_track = AppView::focus_track(3, "Album", 9);

    visit(&layout, cx, &[album_track, make_second_view()]);
    click(cx, "header-back");

    assert_eq!(
        current_view(&layout, cx),
        AppView::Album {
            album_id: 3,
            title: "Album".into()
        }
    );
}

fn tall_view() -> AppView {
    let playlists = (0..60)
        .map(|index| ProfilePlaylistSummary {
            id: format!("p{index}"),
            title: format!("Playlist {index}"),
            access_type: None,
            number_of_tracks: Some(1),
            cover_url: None,
        })
        .collect();
    AppView::ProfilePlaylists {
        playlists,
        profile_name: "Tall".into(),
    }
}

fn draw_frames(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.draw(cx).clear(cx);
        });
    }
}

#[gpui_kit::test]
fn going_back_restores_the_scroll_position_of_the_page(cx: &mut TestAppContext) {
    let (layout, cx) = open_layout(cx);
    visit(&layout, cx, &[tall_view()]);
    draw_frames(cx);
    cx.simulate_event(ScrollEvent {
        position: point(px(700.), px(400.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(-500.))),
        ..Default::default()
    });
    draw_frames(cx);
    let scrolled_offset = layout.read_with(cx, |layout, cx| layout.scroll_offset(cx));
    assert!(
        scrolled_offset > 300.,
        "the page did not scroll: {scrolled_offset}"
    );

    visit(&layout, cx, &[make_second_view()]);
    draw_frames(cx);
    assert_eq!(
        layout.read_with(cx, |layout, cx| layout.scroll_offset(cx)),
        0.
    );
    click(cx, "header-back");
    draw_frames(cx);

    let restored_offset = layout.read_with(cx, |layout, cx| layout.scroll_offset(cx));
    assert!(
        (restored_offset - scrolled_offset).abs() < 1.,
        "restored {restored_offset}, left at {scrolled_offset}"
    );
}

#[gpui_kit::test]
fn refreshing_the_page_keeps_its_scroll_position(cx: &mut TestAppContext) {
    let (layout, cx) = open_layout(cx);
    visit(&layout, cx, &[tall_view()]);
    draw_frames(cx);
    cx.simulate_event(ScrollEvent {
        position: point(px(700.), px(400.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(-500.))),
        ..Default::default()
    });
    draw_frames(cx);
    let scrolled_offset = layout.read_with(cx, |layout, cx| layout.scroll_offset(cx));

    layout.update(cx, |layout, cx| layout.refresh_page(cx));
    draw_frames(cx);

    let refreshed_offset = layout.read_with(cx, |layout, cx| layout.scroll_offset(cx));
    assert!(
        (refreshed_offset - scrolled_offset).abs() < 1.,
        "refreshed {refreshed_offset}, left at {scrolled_offset}"
    );
}

#[gpui_kit::test]
fn the_player_bar_title_opens_the_album_page(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_theme(DEFAULT_THEME, cx);
        cx.set_global(ArtworkCache::default());
    });
    let _server = connect_library(cx, |_| {});
    let (layout, cx) = build_layout(cx);
    let track = serde_json::from_value(serde_json::json!({
        "id": 1, "title": "Song", "duration": 180,
        "artist": { "id": 2, "name": "Artist" },
        "album": { "id": 3, "title": "Album" },
    }))
    .unwrap();
    let source = crate::playback::PlaybackSource {
        kind: "search".into(),
        id: "q".into(),
        name: "Query".into(),
    };
    layout.update(cx, |layout, cx| {
        layout.player.update(cx, |player, cx| {
            player.play_queue(vec![track], 0, source, cx)
        });
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));

    click(cx, "track-title");

    assert_eq!(
        current_view(&layout, cx),
        AppView::Album {
            album_id: 3,
            title: "Album".into()
        }
    );
}
