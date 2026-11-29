use gpui_kit::{px, KeyDownEvent, Keystroke, TestAppContext};

use super::{
    build_albums, build_row, draw, open_tv, press, read_focus, serve_album_tracks, wait_for,
};
use crate::tv::TvMode;

#[gpui_kit::test]
fn arrows_move_focus_between_cards_and_stop_at_the_edges(cx: &mut TestAppContext) {
    let (shell, _, cx) = open_tv(
        cx,
        vec![
            build_row("First", build_albums(1..4)),
            build_row("Second", build_albums(4..6)),
        ],
    );
    let steps = [
        ("", "tv-home-0-0"),
        ("right", "tv-home-0-1"),
        ("right", "tv-home-0-2"),
        ("right", "tv-home-0-2"),
        ("down", "tv-home-1-1"),
        ("down", "tv-home-1-1"),
        ("up", "tv-home-0-2"),
        ("up", "tv-home-0-2"),
    ];
    for (keys, expected) in steps {
        press(cx, keys);
        assert_eq!(
            read_focus(&shell, cx).as_deref(),
            Some(expected),
            "after {keys:?}"
        );
    }
}

#[gpui_kit::test]
fn the_focus_ring_surrounds_the_focused_card(cx: &mut TestAppContext) {
    let (_, _, cx) = open_tv(cx, vec![build_row("First", build_albums(1..4))]);
    press(cx, "right");

    let ring = cx.debug_bounds("tv-focus-ring").expect("no focus ring");
    let card = cx.debug_bounds("tv-home-0-1").unwrap();

    assert!(ring.contains(&card.origin) && ring.contains(&card.bottom_right()));
    assert!(ring.size.width < card.size.width + px(20.));
}

#[gpui_kit::test]
fn left_enters_the_rail_and_right_returns_to_the_card_left_there(cx: &mut TestAppContext) {
    let (shell, _, cx) = open_tv(cx, vec![build_row("First", build_albums(1..4))]);
    let steps = [
        ("left", "tv-rail-home"),
        ("down", "tv-rail-explore"),
        ("right", "tv-home-0-0"),
        ("right left left", "tv-rail-home"),
        ("right", "tv-home-0-0"),
    ];
    for (keys, expected) in steps {
        press(cx, keys);
        assert_eq!(
            read_focus(&shell, cx).as_deref(),
            Some(expected),
            "after {keys:?}"
        );
    }
}

#[gpui_kit::test]
fn a_card_past_the_window_edge_scrolls_into_view_when_focused(cx: &mut TestAppContext) {
    let (shell, _, cx) = open_tv(cx, vec![build_row("First", build_albums(1..13))]);

    press(cx, &["right"; 9].join(" "));

    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-home-0-9"));
    let card = cx.debug_bounds("tv-home-0-9").unwrap();
    assert!(
        card.right() <= px(1200.) && card.left() >= px(0.),
        "{card:?}"
    );
}

#[gpui_kit::test]
fn enter_opens_the_item_and_back_returns_to_its_card(cx: &mut TestAppContext) {
    let _server = serve_album_tracks(cx);
    let (shell, _, cx) = open_tv(cx, vec![build_row("First", build_albums(1..4))]);

    press(cx, "right enter");
    wait_for(cx, "tv-list-play");
    assert!(cx.debug_bounds("tv-home-0-0").is_none());
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-list-play"));

    for back in ["escape", "backspace", "back"] {
        press(cx, back);
        assert_eq!(
            read_focus(&shell, cx).as_deref(),
            Some("tv-home-0-1"),
            "{back}"
        );
        press(cx, "enter");
        wait_for(cx, "tv-list-play");
    }
}

#[gpui_kit::test]
fn back_at_home_focuses_the_rail_and_only_its_exit_entry_leaves(cx: &mut TestAppContext) {
    let (shell, _, cx) = open_tv(cx, vec![build_row("First", build_albums(1..4))]);

    press(cx, "right enter escape escape");
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-rail-home"));
    press(cx, "escape");
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-rail-home"));
    assert!(cx.update(|_, cx| TvMode::global(cx).read(cx).is_on()));

    press(cx, "down down down down down down escape");
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-rail-exit"));
    press(cx, "enter");

    assert!(!cx.update(|_, cx| TvMode::global(cx).read(cx).is_on()));
}

#[gpui_kit::test]
fn a_repeated_back_key_is_ignored(cx: &mut TestAppContext) {
    let _server = serve_album_tracks(cx);
    let (_, _, cx) = open_tv(cx, vec![build_row("First", build_albums(1..4))]);
    press(cx, "enter");
    wait_for(cx, "tv-list-play");

    cx.simulate_event(KeyDownEvent {
        keystroke: Keystroke::parse("escape").unwrap(),
        is_held: true,
        prefer_character_input: false,
    });
    draw(cx);

    assert!(cx.debug_bounds("tv-list-play").is_some());
    assert!(cx.update(|_, cx| TvMode::global(cx).read(cx).is_on()));
}

#[gpui_kit::test]
fn right_from_the_rail_reaches_the_item_screen(cx: &mut TestAppContext) {
    let _server = serve_album_tracks(cx);
    let (shell, _, cx) = open_tv(cx, vec![build_row("First", build_albums(1..4))]);

    press(cx, "enter");
    wait_for(cx, "tv-list-play");
    press(cx, "left");
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-rail-home"));
    press(cx, "right");

    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-list-play"));
}

#[gpui_kit::test]
fn home_on_the_rail_keeps_the_card_left_there(cx: &mut TestAppContext) {
    let (shell, _, cx) = open_tv(
        cx,
        vec![
            build_row("First", build_albums(1..4)),
            build_row("Second", build_albums(4..7)),
        ],
    );

    press(cx, "down right left left");
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-rail-home"));
    press(cx, "enter");

    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-home-1-0"));
}

#[gpui_kit::test]
fn right_from_the_rail_returns_to_the_card_left_in_a_lower_row(cx: &mut TestAppContext) {
    let (shell, _, cx) = open_tv(
        cx,
        vec![
            build_row("First", build_albums(1..4)),
            build_row("Second", build_albums(4..7)),
        ],
    );

    press(cx, "down left right");

    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-home-1-0"));
}
