use gpui_kit::{px, Entity, TestAppContext, VisualTestContext};
use tidal_client::tidal_api::{FavoriteKind, TidalTrack};

use super::now_playing::{build_track, hold_streams, read_current_track, start_queue, HeldStreams};
use super::{open_tv, press, read_focus, wait_for};
use crate::collection::test_support::wait_until;
use crate::collection::Library;
use crate::playback::{GaplessSettings, PlaybackSource, Player};
use crate::tv::TvShell;

pub(super) fn open_now_playing(
    cx: &mut TestAppContext,
) -> (
    HeldStreams,
    Entity<TvShell>,
    Entity<Player>,
    &mut VisualTestContext,
) {
    let streams = hold_streams(cx);
    let (shell, player, cx) = open_tv(cx, vec![]);
    start_queue(&player, cx);
    press(cx, "left down down down down down enter");
    wait_for(cx, "tv-now-playing-title");
    (streams, shell, player, cx)
}

pub(super) fn focus(shell: &Entity<TvShell>, id: &'static str, cx: &mut VisualTestContext) {
    shell.update(cx, |shell, _| shell.ring.focus(Some(id.into())));
    press(cx, "");
}

#[gpui_kit::test]
fn the_seek_bar_takes_left_and_right_without_moving_focus(cx: &mut TestAppContext) {
    let (_streams, shell, player, cx) = open_now_playing(cx);
    player.update(cx, |player, cx| player.force_position(42., true, cx));

    press(cx, "up");
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-seek"));
    press(cx, "right right left");

    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-seek"));
    assert_eq!(
        player.read_with(cx, |player, _| player.position_secs()),
        52.
    );
    press(cx, "down");
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-play"));
}

#[gpui_kit::test]
fn the_volume_bar_steps_the_volume(cx: &mut TestAppContext) {
    let (_streams, shell, player, cx) = open_now_playing(cx);
    focus(&shell, "tv-volume", cx);

    press(cx, "left left right");

    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-volume"));
    assert!((player.read_with(cx, |player, _| player.volume()) - 0.95).abs() < 0.001);
}

#[gpui_kit::test]
fn like_adds_the_track_to_loved_tracks(cx: &mut TestAppContext) {
    let (_streams, shell, _, cx) = open_now_playing(cx);
    focus(&shell, "tv-like", cx);

    press(cx, "enter");

    wait_until(cx, |cx| {
        cx.update(|_, cx| {
            Library::global(cx)
                .read(cx)
                .is_favorite(FavoriteKind::Track, "1")
        })
    });
}

#[gpui_kit::test]
fn the_lyrics_toggle_swaps_the_cover_for_lyrics(cx: &mut TestAppContext) {
    let (_streams, shell, _, cx) = open_now_playing(cx);
    assert!(cx.debug_bounds("tv-lyrics").is_none());
    focus(&shell, "tv-lyrics-toggle", cx);

    press(cx, "enter");
    assert!(cx.debug_bounds("tv-lyrics").is_some());
    press(cx, "enter");

    assert!(cx.debug_bounds("tv-lyrics").is_none());
}

#[gpui_kit::test]
fn a_queued_track_plays_from_the_queue(cx: &mut TestAppContext) {
    let (_streams, shell, player, cx) = open_now_playing(cx);
    assert!(cx.debug_bounds("tv-queue-2").is_none());
    focus(&shell, "tv-queue-0", cx);

    press(cx, "enter");

    wait_until(cx, |cx| read_current_track(&player, cx) == Some(2));
    press(cx, "");
    assert!(cx.debug_bounds("tv-queue-0").is_some());
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-play"));
}

fn start_long_queue(player: &Entity<Player>, cx: &mut VisualTestContext) {
    let tracks: Vec<TidalTrack> = (1..=40)
        .map(|id| serde_json::from_value(build_track(id)).unwrap())
        .collect();
    let source = PlaybackSource {
        kind: "album".into(),
        id: "9".into(),
        name: "Album".into(),
    };
    player.update(cx, |player, cx| player.play_queue(tracks, 0, source, cx));
    wait_until(cx, |cx| read_current_track(player, cx) == Some(1));
    press(cx, "");
}

#[gpui_kit::test]
fn a_long_queue_shows_its_next_thirty_and_scrolls_back_up(cx: &mut TestAppContext) {
    let (_streams, shell, player, cx) = open_now_playing(cx);
    start_long_queue(&player, cx);
    assert!(cx.debug_bounds("tv-queue-29").is_some());
    assert!(cx.debug_bounds("tv-queue-30").is_none());
    focus(&shell, "tv-queue-0", cx);
    press(cx, &["down"; 15].join(" "));
    assert!(cx.debug_bounds("tv-play").unwrap().bottom() < px(0.));

    for _ in 0..20 {
        press(cx, "up");
        let focused_id = read_focus(&shell, cx).unwrap();
        let selector: &'static str = Box::leak(focused_id.clone().into_boxed_str());
        let bounds = cx.debug_bounds(selector).unwrap();
        assert!(
            bounds.top() >= px(0.) && bounds.bottom() <= px(800.),
            "{focused_id} {bounds:?}"
        );
    }

    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-playing-from"));
}

#[gpui_kit::test]
fn up_and_down_leave_the_volume_bar(cx: &mut TestAppContext) {
    let (_streams, shell, _, cx) = open_now_playing(cx);
    focus(&shell, "tv-volume", cx);

    press(cx, "up");

    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-like"));
}

#[gpui_kit::test]
fn bit_perfect_output_hides_the_volume_bar(cx: &mut TestAppContext) {
    let (_streams, _, player, cx) = open_now_playing(cx);
    assert!(cx.debug_bounds("tv-volume").is_some());
    let settings = GaplessSettings {
        is_gapless: false,
        is_exclusive: true,
        is_bit_perfect: true,
    };

    player.update(cx, |player, cx| player.apply_gapless_settings(settings, cx));
    press(cx, "");

    assert!(cx.debug_bounds("tv-volume").is_none());
}

#[gpui_kit::test]
fn up_from_a_toggle_goes_to_the_button_straight_above(cx: &mut TestAppContext) {
    let (_streams, shell, _, cx) = open_now_playing(cx);
    let cases = [
        ("tv-like", "tv-shuffle"),
        ("tv-lyrics-toggle", "tv-previous"),
    ];
    for (start, expected) in cases {
        focus(&shell, "tv-next", cx);
        focus(&shell, start, cx);

        press(cx, "up");

        assert_eq!(
            read_focus(&shell, cx).as_deref(),
            Some(expected),
            "from {start}"
        );
    }
}
