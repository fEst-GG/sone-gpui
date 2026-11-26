use gpui_kit::{Entity, EntityId, TestAppContext, VisualTestContext};

use super::layout_class::{open_playing_layout, resize};
use super::{click, current_view, Layout};

const TINY_SIZES: [(f32, f32); 2] = [(300., 330.), (620., 330.)];
const MINI_CONTROLS: [&str; 5] = [
    "mini-player",
    "mini-play",
    "mini-previous",
    "mini-next",
    "mini-art",
];
const SHELL_PARTS: [&str; 7] = [
    "sidebar",
    "tab-bar",
    "mini-bar",
    "play-pause",
    "header-back",
    "search-bar",
    "now-playing-drawer",
];
const WINDOW_CHROME: [&str; 5] = [
    "mini-drag",
    "mini-close",
    "mini-grip",
    "mini-north",
    "mini-south-east",
];

fn count_shown(cx: &mut VisualTestContext, selectors: &[&'static str]) -> usize {
    selectors
        .iter()
        .filter(|selector| cx.debug_bounds(selector).is_some())
        .count()
}

fn read_view_ids(layout: &Entity<Layout>, cx: &VisualTestContext) -> [EntityId; 3] {
    layout.read_with(cx, |layout, _| {
        [
            layout.player_bar.entity_id(),
            layout.drawer_view.entity_id(),
            layout.sidebar.entity_id(),
        ]
    })
}

#[gpui_kit::test]
fn tiny_shows_the_mini_controls_without_the_shell_or_the_window_chrome(cx: &mut TestAppContext) {
    let (_layout, cx) = open_playing_layout(cx);
    for (width, height) in TINY_SIZES {
        resize(cx, width, height);

        let shown = (
            count_shown(cx, &MINI_CONTROLS),
            count_shown(cx, &SHELL_PARTS),
            count_shown(cx, &WINDOW_CHROME),
        );
        assert_eq!(shown, (MINI_CONTROLS.len(), 0, 0), "at {width}x{height}");
    }
}

#[gpui_kit::test]
fn growing_out_of_tiny_brings_the_shell_back(cx: &mut TestAppContext) {
    let (_layout, cx) = open_playing_layout(cx);
    resize(cx, 300., 330.);
    assert!(cx.debug_bounds("mini-play").is_some());

    resize(cx, 620., 680.);
    assert_eq!(count_shown(cx, &["tab-bar", "mini-bar"]), 2);
    assert!(cx.debug_bounds("mini-play").is_none());

    resize(cx, 300., 330.);
    resize(cx, 1600., 1000.);
    assert_eq!(count_shown(cx, &["sidebar", "play-pause"]), 2);
    assert!(cx.debug_bounds("mini-play").is_none());
}

#[gpui_kit::test]
fn flipping_through_tiny_keeps_the_views_of_the_shell(cx: &mut TestAppContext) {
    let (layout, cx) = open_playing_layout(cx);
    resize(cx, 1600., 1000.);
    let ids = read_view_ids(&layout, cx);

    for (width, height) in [(300., 330.), (620., 680.), (300., 330.), (1600., 1000.)] {
        resize(cx, width, height);

        assert_eq!(read_view_ids(&layout, cx), ids, "at {width}x{height}");
    }
}

#[gpui_kit::test]
fn the_tiny_controls_act_on_the_player_and_the_links_stay_inert(cx: &mut TestAppContext) {
    let (layout, cx) = open_playing_layout(cx);
    resize(cx, 300., 330.);
    let is_playing = |layout: &Entity<Layout>, cx: &VisualTestContext| {
        layout.read_with(cx, |layout, cx| layout.player.read(cx).is_playing())
    };
    let was_playing = is_playing(&layout, cx);

    click(cx, "mini-play");
    assert_ne!(is_playing(&layout, cx), was_playing);

    let view = layout.read_with(cx, |layout, _| layout.current_view().clone());
    for selector in ["mini-art", "mini-title", "mini-artist"] {
        click(cx, selector);

        assert_eq!(count_shown(cx, &MINI_CONTROLS), MINI_CONTROLS.len());
        assert_eq!(current_view(&layout, cx), view, "{selector}");
    }
}
