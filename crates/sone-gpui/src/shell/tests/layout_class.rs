use std::time::Duration;

use gpui_kit::{px, size, Entity, TestAppContext, VisualTestContext};

use super::{build_layout, Layout};
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::artwork::ArtworkCache;
use crate::collection::test_support::{connect_library, serve_next_stream};
use crate::window_layout::AdaptiveLayout;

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

fn resize(cx: &mut VisualTestContext, width: f32, height: f32) {
    let viewport = size(px(width), px(height));
    cx.update(|_, cx| {
        AdaptiveLayout::global(cx).update(cx, |layout, cx| layout.apply_viewport_size(viewport, cx))
    });
    cx.simulate_resize(viewport);
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn open_playing_layout(cx: &mut TestAppContext) -> (Entity<Layout>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_theme(DEFAULT_THEME, cx);
        cx.set_global(ArtworkCache::default());
    });
    let server = connect_library(cx, |_| {});
    serve_next_stream(&server);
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
    (layout, cx)
}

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
