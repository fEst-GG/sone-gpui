use std::time::Duration;

use gpui_kit::{
    point, px, size, Entity, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext,
};

use super::{
    build_layout, click, current_view, draw_frames, make_second_view, tall_view, visit, Layout,
};
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::artwork::ArtworkCache;
use crate::collection::test_support::{connect_library, serve_next_stream};
use crate::navigation::AppView;
use crate::window_layout::AdaptiveLayout;
use tidal_client::tidal_api::TidalTrack;

const STREAM_COUNT: usize = 6;
const SHELL_SELECTORS: [&str; 8] = [
    "sidebar",
    "header-back",
    "header-forward",
    "user-menu-button",
    "library-title",
    "track-art",
    "track-title",
    "play-pause",
];

pub(super) fn resize(cx: &mut VisualTestContext, width: f32, height: f32) {
    let viewport = size(px(width), px(height));
    cx.update(|_, cx| {
        AdaptiveLayout::global(cx).update(cx, |layout, cx| layout.apply_viewport_size(viewport, cx))
    });
    cx.simulate_resize(viewport);
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

pub(super) fn open_playing_layout(
    cx: &mut TestAppContext,
) -> (Entity<Layout>, &mut VisualTestContext) {
    let track = serde_json::from_value(serde_json::json!({
        "id": 1, "title": "Song", "duration": 180,
        "artist": { "id": 2, "name": "Artist" },
        "album": { "id": 3, "title": "Album" },
    }))
    .unwrap();
    open_playing_layout_with_tracks(cx, vec![track])
}

pub(super) fn open_playing_layout_with_tracks(
    cx: &mut TestAppContext,
    tracks: Vec<TidalTrack>,
) -> (Entity<Layout>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_theme(DEFAULT_THEME, cx);
        cx.set_global(ArtworkCache::default());
    });
    let server = connect_library(cx, |_| {});
    for _ in 0..STREAM_COUNT {
        serve_next_stream(&server);
    }
    let (layout, cx) = build_layout(cx);
    cx.update(|_, cx| cx.set_global(ServerGuard(server)));
    let source = crate::playback::PlaybackSource {
        kind: "playlist".into(),
        id: "q".into(),
        name: "Query".into(),
    };
    layout.update(cx, |layout, cx| {
        layout
            .player
            .update(cx, |player, cx| player.play_queue(tracks, 0, source, cx));
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    (layout, cx)
}

pub(super) struct ServerGuard(pub(super) fake_tidal::FakeTidal);

impl gpui_kit::Global for ServerGuard {}

type Rect = (f32, f32, f32, f32);

const WIDE_SHELL: [Option<Rect>; 8] = [
    Some((0., 0., 280., 910.)),
    Some((304., 16., 32., 32.)),
    Some((344., 16., 32., 32.)),
    Some((1544., 16., 32., 32.)),
    Some((52., 150., 179., 20.)),
    Some((16., 923.5, 64., 64.)),
    Some((92., 926.5, 32., 16.)),
    Some((782., 926.5, 36., 36.)),
];

const NARROW_SHELL: [Option<Rect>; 8] = [
    Some((0., 0., 240., 710.)),
    Some((264., 16., 32., 32.)),
    Some((304., 16., 32., 32.)),
    Some((944., 16., 32., 32.)),
    Some((52., 150., 179., 20.)),
    Some((8., 723.5, 64., 64.)),
    Some((84., 726.5, 32., 16.)),
    Some((482., 726.5, 36., 36.)),
];

const RAIL_SHELL: [Option<Rect>; 8] = [
    Some((0., 0., 60., 610.)),
    Some((84., 16., 32., 32.)),
    Some((124., 16., 32., 32.)),
    Some((744., 16., 32., 32.)),
    None,
    Some((8., 623.5, 64., 64.)),
    Some((84., 626.5, 32., 16.)),
    Some((382., 626.5, 36., 36.)),
];

fn measure_shell(cx: &mut VisualTestContext) -> Vec<Option<Rect>> {
    SHELL_SELECTORS
        .into_iter()
        .map(|selector| {
            cx.debug_bounds(selector).map(|bounds| {
                (
                    f32::from(bounds.origin.x),
                    f32::from(bounds.origin.y),
                    f32::from(bounds.size.width),
                    f32::from(bounds.size.height),
                )
            })
        })
        .collect()
}

#[gpui_kit::test]
fn the_desktop_shell_keeps_its_bounds_in_every_desktop_class(cx: &mut TestAppContext) {
    let (_layout, cx) = open_playing_layout(cx);
    for (width, height, expected) in [
        (1600., 1000., WIDE_SHELL),
        (1000., 800., NARROW_SHELL),
        (800., 700., RAIL_SHELL),
    ] {
        resize(cx, width, height);
        assert_eq!(measure_shell(cx), expected, "at {width}x{height}");
    }
}

fn scroll_page(layout: &Entity<Layout>, cx: &mut VisualTestContext) -> f32 {
    cx.simulate_event(ScrollEvent {
        position: point(px(900.), px(400.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(-500.))),
        ..Default::default()
    });
    draw_frames(cx);
    layout.read_with(cx, |layout, cx| layout.scroll_offset(cx))
}

fn measure_sidebar_width(cx: &mut VisualTestContext) -> Option<f32> {
    cx.debug_bounds("sidebar")
        .map(|bounds| f32::from(bounds.size.width))
}

#[gpui_kit::test]
fn a_trip_through_mobile_keeps_the_view_its_history_and_its_scroll(cx: &mut TestAppContext) {
    let (layout, cx) = open_playing_layout(cx);
    resize(cx, 1600., 1000.);
    visit(&layout, cx, &[make_second_view(), tall_view()]);
    draw_frames(cx);
    let offset = scroll_page(&layout, cx);
    assert!(offset > 300., "the page did not scroll: {offset}");

    for (width, height) in [(620., 680.), (1600., 1000.)] {
        resize(cx, width, height);
        draw_frames(cx);

        assert_eq!(
            current_view(&layout, cx),
            tall_view(),
            "at {width}x{height}"
        );
        let kept_offset = layout.read_with(cx, |layout, cx| layout.scroll_offset(cx));
        assert!(
            (kept_offset - offset).abs() < 1.,
            "at {width}x{height}: {kept_offset}, left at {offset}"
        );
    }
    click(cx, "header-back");
    assert_eq!(current_view(&layout, cx), make_second_view());
}

#[gpui_kit::test]
fn the_library_page_leaves_the_sidebar_mode_alone(cx: &mut TestAppContext) {
    let (layout, cx) = open_playing_layout(cx);
    resize(cx, 1600., 1000.);
    click(cx, "library-collapse");
    resize(cx, 1600., 1000.);
    assert_eq!(measure_sidebar_width(cx), Some(60.));

    visit(&layout, cx, &[AppView::Library]);
    resize(cx, 1600., 1000.);
    assert_eq!(measure_sidebar_width(cx), Some(60.));
    assert!(cx.debug_bounds("library-title").is_some());
    assert!(cx.debug_bounds("library-collapse").is_none());

    resize(cx, 620., 680.);
    click(cx, "tab-bar-home-idle");
    resize(cx, 1600., 1000.);

    assert_eq!(measure_sidebar_width(cx), Some(60.));
    assert!(cx.debug_bounds("library-title").is_none());
    assert!(cx.debug_bounds("library-collapse").is_some());
}
