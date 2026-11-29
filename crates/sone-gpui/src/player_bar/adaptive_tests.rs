use std::time::Duration;

use fake_tidal::FakeTidal;
use gpui_kit::{
    point, px, size, Bounds, Entity, Modifiers, Pixels, ScrollDelta, ScrollEvent, TestAppContext,
    VisualTestContext,
};

use super::overflow::BarLayout;
use super::tests::{build_player_bar, play_track};
use crate::collection::test_support::connect_library;
use crate::maximized_player::MaximizedPlayer;
use crate::mini_player::MiniPlayer;
use crate::now_playing::{Drawer, DrawerTab};
use crate::playback::Player;
use crate::window_layout::{AdaptiveLayout, LayoutClass};

const BAR_CONTROLS: [&str; 16] = [
    "track-art",
    "track-title",
    "heart-1-false",
    "player-more",
    "shuffle",
    "previous",
    "play-pause",
    "next",
    "repeat",
    "quality-badge",
    "volume-mute",
    "player-overflow",
    "drawer-button-Lyrics-idle",
    "drawer-button-Play queue-idle",
    "mini-player-idle",
    "maximize",
];

const CLASS_WIDTHS: [(LayoutClass, f32); 5] = [
    (LayoutClass::Wide, 1270.),
    (LayoutClass::Narrow, 940.),
    (LayoutClass::Rail, 760.),
    (LayoutClass::Mobile, 620.),
    (LayoutClass::Tiny, 400.),
];

fn play_lossless_track(player: &Entity<Player>, cx: &mut VisualTestContext) {
    play_track(
        player,
        serde_json::json!({
            "id": 1, "title": "A rather long song title", "duration": 180,
            "audioQuality": "LOSSLESS",
            "artist": { "id": 2, "name": "Artist" },
            "album": { "id": 3, "title": "Album", "cover": "a-b-c" },
        }),
        "playlist",
        cx,
    );
}

fn resize(cx: &mut VisualTestContext, width: f32) {
    let viewport = size(px(width), px(400.));
    cx.update(|_, cx| {
        AdaptiveLayout::global(cx).update(cx, |layout, cx| layout.apply_viewport_size(viewport, cx))
    });
    cx.simulate_resize(viewport);
    cx.run_until_parked();
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn open_at(
    cx: &mut TestAppContext,
    width: f32,
) -> (FakeTidal, Entity<Player>, &mut VisualTestContext) {
    let server = connect_library(cx, |_| {});
    let (player, _, cx) = build_player_bar(cx);
    cx.update(|_, cx| {
        MaximizedPlayer::init(player.clone(), cx);
        crate::video::VideoPlayer::init(player.clone(), cx);
    });
    play_lossless_track(&player, cx);
    resize(cx, width);
    (server, player, cx)
}

fn list_present_controls(cx: &mut VisualTestContext) -> Vec<&'static str> {
    BAR_CONTROLS
        .into_iter()
        .filter(|selector| cx.debug_bounds(selector).is_some())
        .collect()
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).unwrap();
    cx.simulate_click(bounds.center(), Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn intersects(a: Bounds<Pixels>, b: Bounds<Pixels>) -> bool {
    a.left() < b.right() && b.left() < a.right() && a.top() < b.bottom() && b.top() < a.bottom()
}

#[test]
fn only_the_wide_class_keeps_the_full_button_row() {
    let layouts = [
        LayoutClass::Wide,
        LayoutClass::Narrow,
        LayoutClass::Rail,
        LayoutClass::Mobile,
        LayoutClass::Tiny,
    ]
    .map(BarLayout::for_class);
    assert!(!layouts[0].is_compact);
    assert!(layouts[1..].iter().all(|layout| layout.is_compact));
    assert_eq!(
        layouts.map(|layout| layout.has_inline_badge),
        [true, true, true, false, false]
    );
}

#[gpui_kit::test]
fn each_class_shows_its_controls_inline_or_in_the_overflow(cx: &mut TestAppContext) {
    let common = [
        "track-art",
        "track-title",
        "shuffle",
        "previous",
        "play-pause",
        "next",
        "repeat",
        "volume-mute",
    ];
    let full = [
        "heart-1-false",
        "player-more",
        "quality-badge",
        "drawer-button-Lyrics-idle",
        "drawer-button-Play queue-idle",
        "mini-player-idle",
        "maximize",
    ];
    let compact = [
        "heart-1-false",
        "player-more",
        "quality-badge",
        "player-overflow",
    ];
    let mobile = ["player-overflow"];
    let expected = [
        [&common[..], &full[..]].concat(),
        [&common[..], &compact[..]].concat(),
        [&common[..], &compact[..]].concat(),
        [&common[..], &mobile[..]].concat(),
        [&common[..], &mobile[..]].concat(),
    ];
    for ((class, width), expected) in CLASS_WIDTHS.into_iter().zip(expected) {
        let (_server, _, cx) = open_at(cx, width);
        let mut expected = expected;
        expected.sort_unstable();
        let mut actual = list_present_controls(cx);
        actual.sort_unstable();
        assert_eq!(actual, expected, "{class:?} at {width}px");
    }
}

#[gpui_kit::test]
fn no_two_controls_overlap_from_the_wide_class_down_to_400_px(cx: &mut TestAppContext) {
    for width in [1100., 940., 900., 840., 760., 700., 620., 500., 400.] {
        let (_server, _, cx) = open_at(cx, width);
        let controls: Vec<_> = list_present_controls(cx)
            .into_iter()
            .map(|selector| (selector, cx.debug_bounds(selector).unwrap()))
            .collect();
        for (selector, bounds) in &controls {
            assert!(
                bounds.left() >= px(0.) && bounds.right() <= px(width),
                "{selector} leaves the window at {width}px"
            );
        }
        for (index, (first, first_bounds)) in controls.iter().enumerate() {
            for (second, second_bounds) in &controls[index + 1..] {
                assert!(
                    !intersects(*first_bounds, *second_bounds),
                    "{first} overlaps {second} at {width}px"
                );
            }
        }
    }
}

#[gpui_kit::test]
fn the_overflow_menu_lists_what_left_the_bar(cx: &mut TestAppContext) {
    let (_server, _, cx) = open_at(cx, 760.);
    assert!(cx.debug_bounds("overflow-drawer-Lyrics").is_none());
    click(cx, "player-overflow");
    for selector in [
        "overflow-drawer-Lyrics",
        "overflow-drawer-Play queue",
        "overflow-mini-player",
        "overflow-maximize",
    ] {
        assert!(cx.debug_bounds(selector).is_some(), "{selector}");
    }
    assert!(cx.debug_bounds("overflow-quality").is_none());
    resize(cx, 500.);
    assert!(cx.debug_bounds("overflow-drawer-Lyrics").is_none());
    click(cx, "player-overflow");
    assert!(cx.debug_bounds("overflow-quality").is_some());
}

#[gpui_kit::test]
fn the_overflow_lyrics_entry_opens_the_lyrics_tab(cx: &mut TestAppContext) {
    let (_server, _, cx) = open_at(cx, 760.);
    click(cx, "player-overflow");
    click(cx, "overflow-drawer-Lyrics");
    let (is_open, tab) = cx.update(|_, cx| {
        let drawer = Drawer::global(cx).read(cx);
        (drawer.is_open(), drawer.tab(cx))
    });
    assert!(is_open && tab == DrawerTab::Lyrics);
    assert!(cx.debug_bounds("overflow-drawer-Lyrics").is_none());
}

#[gpui_kit::test]
fn the_overflow_mini_player_entry_toggles_the_mini_player(cx: &mut TestAppContext) {
    let (_server, _, cx) = open_at(cx, 760.);
    click(cx, "player-overflow");
    click(cx, "overflow-mini-player");
    assert!(cx.update(|_, cx| MiniPlayer::global(cx).read(cx).is_open()));
}

#[gpui_kit::test]
fn the_overflow_fullscreen_entry_opens_the_fullscreen_player(cx: &mut TestAppContext) {
    let (_server, _, cx) = open_at(cx, 760.);
    click(cx, "player-overflow");
    click(cx, "overflow-maximize");
    assert!(cx.update(|_, cx| MaximizedPlayer::global(cx).read(cx).is_open()));
}

#[gpui_kit::test]
fn the_volume_icon_mutes_on_click_and_steps_on_the_wheel(cx: &mut TestAppContext) {
    let (_server, player, cx) = open_at(cx, 760.);
    player.update(cx, |player, cx| player.set_volume(0.5, cx));
    let icon = cx.debug_bounds("volume-mute").unwrap();
    cx.simulate_event(ScrollEvent {
        position: icon.center(),
        delta: ScrollDelta::Pixels(point(px(0.), px(10.))),
        ..Default::default()
    });
    assert!((player.read_with(cx, |player, _| player.volume()) - 0.55).abs() < 0.001);

    click(cx, "volume-mute");
    assert_eq!(player.read_with(cx, |player, _| player.volume()), 0.);
}

#[gpui_kit::test]
fn hovering_the_volume_icon_opens_a_slider_that_sets_the_volume(cx: &mut TestAppContext) {
    let (_server, player, cx) = open_at(cx, 760.);
    assert!(cx.debug_bounds("volume-bar").is_none());
    let icon = cx.debug_bounds("volume-mute").unwrap();
    cx.simulate_mouse_move(icon.center(), None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let bar = cx.debug_bounds("volume-bar").unwrap();
    assert!(bar.bottom() <= icon.top());

    cx.simulate_mouse_move(bar.center(), None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("volume-bar").is_some());
    cx.simulate_click(
        point(bar.origin.x + bar.size.width * 0.25, bar.center().y),
        Modifiers::default(),
    );
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let volume = player.read_with(cx, |player, _| player.volume());
    assert!((volume - 0.25).abs() <= 0.02, "volume {volume}");
}

#[gpui_kit::test]
fn clicking_the_overflow_button_while_its_menu_is_open_closes_it(cx: &mut TestAppContext) {
    let (_server, _, cx) = open_at(cx, 760.);
    click(cx, "player-overflow");
    assert!(cx.debug_bounds("overflow-drawer-Lyrics").is_some());
    click(cx, "player-overflow");
    assert!(cx.debug_bounds("overflow-drawer-Lyrics").is_none());
}

#[gpui_kit::test]
fn the_volume_slider_stays_while_the_pointer_crosses_a_gap(cx: &mut TestAppContext) {
    let (_server, _, cx) = open_at(cx, 760.);
    let icon = cx.debug_bounds("volume-mute").unwrap();
    cx.simulate_mouse_move(icon.center(), None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let gap = point(icon.left() - px(40.), icon.center().y);

    cx.simulate_mouse_move(gap, None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let bar = cx.debug_bounds("volume-bar").unwrap();
    cx.simulate_mouse_move(bar.center(), None, Modifiers::default());
    cx.executor().advance_clock(Duration::from_millis(600));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("volume-bar").is_some());

    cx.simulate_mouse_move(gap, None, Modifiers::default());
    cx.executor().advance_clock(Duration::from_millis(600));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("volume-bar").is_none());
}
