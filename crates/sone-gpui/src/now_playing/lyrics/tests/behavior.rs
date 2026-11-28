use fake_tidal::Fault;
use gpui_kit::{px, Modifiers, TestAppContext, VisualTestContext};

use super::{make_lyrics_body, make_selector, open_lyrics, play_at, wait_for_content, Harness};
use crate::appearance::DerivedTheme;
use crate::now_playing::test_support::{draw, make_tracks};
use crate::pages::test_support::click;

const LINES: [(f32, &str); 4] = [
    (1., "First line"),
    (5., "Second line"),
    (9., "Third line"),
    (13., "Fourth line"),
];

fn synced_body() -> String {
    make_lyrics_body(&LINES, Some("plain text"), Some("Musixmatch"), false)
}

fn open_synced(cx: &mut TestAppContext) -> (Harness, &mut VisualTestContext) {
    let (harness, cx) = open_lyrics(cx, 200, synced_body(), 700., |_, _| {});
    wait_for_content(cx);
    (harness, cx)
}

fn click_line(index: usize, cx: &mut VisualTestContext) {
    let bounds = cx
        .debug_bounds(make_selector("lyrics-line", index))
        .unwrap();
    cx.simulate_click(bounds.center(), Modifiers::default());
    draw(cx);
}

pub(super) fn read_roles(harness: &Harness, cx: &mut VisualTestContext) -> Vec<&'static str> {
    let theme = cx.update(|_, cx| *DerivedTheme::global(cx));
    harness.view.read_with(cx, |view, _| {
        view.animations
            .iter()
            .map(|animation| match animation.target() {
                look if look.growth == 1. && look.color == theme.text_primary => "active",
                look if look.growth == 0. && look.color == theme.text_disabled => "past",
                look if look.growth == 0. && look.color == theme.text_faint => "upcoming",
                _ => "unknown",
            })
            .collect()
    })
}

#[gpui_kit::test]
fn the_tab_shows_a_skeleton_until_the_lyrics_arrive_and_then_the_lines_and_the_provider(
    cx: &mut TestAppContext,
) {
    let mut held_reply = None;
    let (_harness, cx) = open_lyrics(cx, 200, synced_body(), 700., |_, server| {
        held_reply = Some(server.hold_next("GET", "/tracks/1/lyrics"));
    });
    draw(cx);
    assert!(cx.debug_bounds("lyrics-skeleton").is_some());
    assert!(cx.debug_bounds("lyrics-line-0").is_none());

    held_reply.unwrap().release();
    wait_for_content(cx);

    assert!(cx.debug_bounds("lyrics-skeleton").is_none());
    for index in 0..LINES.len() {
        assert!(cx
            .debug_bounds(make_selector("lyrics-line", index))
            .is_some());
    }
    assert!(cx.debug_bounds("lyrics-provider").is_some());
}

#[gpui_kit::test]
fn a_missing_answer_shows_the_empty_state(cx: &mut TestAppContext) {
    let (_harness, cx) = open_lyrics(cx, 404, "{}".into(), 700., |_, _| {});
    wait_for_content(cx);
    assert!(cx.debug_bounds("drawer-empty").is_some());
    assert!(cx.debug_bounds("lyrics-retry").is_none());
    assert!(cx.debug_bounds("lyrics-line-0").is_none());
}

#[gpui_kit::test]
fn an_answer_without_lines_or_text_shows_the_empty_state(cx: &mut TestAppContext) {
    let body = make_lyrics_body(&[], Some(""), Some("Musixmatch"), false);
    let (_harness, cx) = open_lyrics(cx, 200, body, 700., |_, _| {});
    wait_for_content(cx);
    assert!(cx.debug_bounds("drawer-empty").is_some());
    assert!(cx.debug_bounds("lyrics-provider").is_none());
}

#[gpui_kit::test]
fn a_request_that_fails_offers_a_retry_instead_of_the_empty_state(cx: &mut TestAppContext) {
    let (_harness, cx) = open_lyrics(cx, 200, synced_body(), 700., |_, server| {
        server.fail_next("GET", "/tracks/1/lyrics", Fault::DropBeforeApply);
    });
    wait_for_content(cx);
    assert!(cx.debug_bounds("lyrics-failed").is_some());
    assert!(cx.debug_bounds("lyrics-retry").is_some());
    assert!(cx.debug_bounds("drawer-empty").is_none());
    assert!(cx.debug_bounds("lyrics-line-0").is_none());
}

#[gpui_kit::test]
fn the_retry_asks_again_and_shows_the_lyrics(cx: &mut TestAppContext) {
    let (harness, cx) = open_lyrics(cx, 200, synced_body(), 700., |_, server| {
        server.fail_next("GET", "/tracks/1/lyrics", Fault::DropBeforeApply);
    });
    wait_for_content(cx);
    let requests_before = harness.server.requests_to("GET", "/tracks/1/lyrics").len();

    click(cx, "lyrics-retry");
    wait_for_content(cx);

    let requests_after = harness.server.requests_to("GET", "/tracks/1/lyrics").len();
    assert_eq!(requests_after, requests_before + 1);
    assert!(cx.debug_bounds("lyrics-line-0").is_some());
    assert!(cx.debug_bounds("lyrics-failed").is_none());
}

#[gpui_kit::test]
fn lyrics_without_timing_show_as_plain_text_with_the_provider(cx: &mut TestAppContext) {
    let body = make_lyrics_body(&[], Some("one\ntwo"), Some("Musixmatch"), false);
    let (_harness, cx) = open_lyrics(cx, 200, body, 700., |_, _| {});
    wait_for_content(cx);
    assert!(cx.debug_bounds("lyrics-plain").is_some());
    assert!(cx.debug_bounds("lyrics-provider").is_some());
    assert!(cx.debug_bounds("lyrics-line-0").is_none());
}

#[gpui_kit::test]
fn right_to_left_lyrics_align_to_the_right_edge_of_the_column(cx: &mut TestAppContext) {
    let body = make_lyrics_body(&LINES, None, None, true);
    let (_harness, cx) = open_lyrics(cx, 200, body, 700., |_, _| {});
    wait_for_content(cx);
    let viewport = cx.debug_bounds("lyrics-viewport").unwrap();
    let line = cx.debug_bounds("lyrics-line-0").unwrap();
    assert!(line.right() > viewport.right() - px(30.));
    assert!(line.left() > viewport.left() + px(100.));
}

#[gpui_kit::test]
fn left_to_right_lyrics_align_to_the_left_edge_of_the_column(cx: &mut TestAppContext) {
    let (_harness, cx) = open_synced(cx);
    let viewport = cx.debug_bounds("lyrics-viewport").unwrap();
    let line = cx.debug_bounds("lyrics-line-0").unwrap();
    assert!(line.left() < viewport.left() + px(1.));
    assert!(line.right() < viewport.right() - px(100.));
}

#[gpui_kit::test]
fn the_lines_before_the_active_one_are_past_and_the_rest_upcoming(cx: &mut TestAppContext) {
    let (harness, cx) = open_synced(cx);
    assert_eq!(read_roles(&harness, cx), ["upcoming"; 4]);

    play_at(&harness, 0.5, cx);
    assert_eq!(read_roles(&harness, cx), ["upcoming"; 4]);

    play_at(&harness, 9.5, cx);
    assert_eq!(
        read_roles(&harness, cx),
        ["past", "past", "active", "upcoming"]
    );

    play_at(&harness, 100., cx);
    assert_eq!(read_roles(&harness, cx), ["past", "past", "past", "active"]);
}

#[gpui_kit::test]
fn clicking_a_line_seeks_to_it_and_highlights_it_while_paused(cx: &mut TestAppContext) {
    let (harness, cx) = open_synced(cx);
    harness
        .player
        .update(cx, |player, cx| player.force_position(2., false, cx));
    draw(cx);

    click_line(2, cx);

    assert_eq!(harness.player.read_with(cx, |p, _| p.position_secs()), 9.);
    assert_eq!(
        read_roles(&harness, cx),
        ["past", "past", "active", "upcoming"]
    );
}

#[gpui_kit::test]
fn a_new_track_shows_the_skeleton_and_starts_without_an_active_line(cx: &mut TestAppContext) {
    let (harness, cx) = open_synced(cx);
    play_at(&harness, 9.5, cx);
    let mut held_reply = None;
    held_reply.replace(harness.server.hold_next("GET", "/tracks/2/lyrics"));

    harness.player.update(cx, |player, cx| {
        player.play_track(make_tracks(&[2]).remove(0), cx)
    });
    draw(cx);

    assert!(cx.debug_bounds("lyrics-skeleton").is_some());
    assert!(harness.view.read_with(cx, |view, _| view.active.is_none()));
    held_reply.unwrap().release();
    wait_for_content(cx);
    assert!(cx.debug_bounds("lyrics-line-0").is_some());
}

#[gpui_kit::test]
fn returning_to_a_track_reuses_its_lyrics_without_a_request(cx: &mut TestAppContext) {
    let (harness, cx) = open_synced(cx);
    harness.player.update(cx, |player, cx| {
        player.play_track(make_tracks(&[2]).remove(0), cx)
    });
    wait_for_content(cx);
    harness.player.update(cx, |player, cx| {
        player.play_track(make_tracks(&[1]).remove(0), cx)
    });
    draw(cx);

    assert!(cx.debug_bounds("lyrics-skeleton").is_none());
    assert!(cx.debug_bounds("lyrics-line-0").is_some());
    assert_eq!(
        harness.server.requests_to("GET", "/tracks/1/lyrics").len(),
        1
    );
}

#[gpui_kit::test]
fn the_gap_before_the_first_line_and_after_the_last_has_no_active_line(cx: &mut TestAppContext) {
    let (harness, cx) = open_synced(cx);
    play_at(&harness, 5.5, cx);
    assert_eq!(harness.view.read_with(cx, |view, _| view.active), Some(1));

    play_at(&harness, 0., cx);

    assert_eq!(harness.view.read_with(cx, |view, _| view.active), None);
}

#[gpui_kit::test]
fn lyrics_that_open_with_an_active_line_do_not_animate_from_the_upcoming_look(
    cx: &mut TestAppContext,
) {
    let mut held_reply = None;
    let (harness, cx) = open_lyrics(cx, 200, synced_body(), 700., |_, server| {
        held_reply = Some(server.hold_next("GET", "/tracks/1/lyrics"));
    });
    harness.view.update(cx, |view, _| view.active = Some(2));

    held_reply.unwrap().release();
    wait_for_content(cx);

    assert_eq!(
        read_roles(&harness, cx),
        ["past", "past", "active", "upcoming"]
    );
    let is_animating = harness.view.read_with(cx, |view, _| {
        let now = std::time::Instant::now();
        view.animations
            .iter()
            .any(|animation| animation.is_running(now))
    });
    assert!(!is_animating);
}
