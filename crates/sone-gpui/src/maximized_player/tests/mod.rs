mod lyrics;
mod view;

use fake_tidal::FakeTidal;
use gpui_kit::base::Root;
use gpui_kit::{px, size, AppContext, Entity, Modifiers, TestAppContext, VisualTestContext};

use sone_services::mpris::MprisRequest;

use super::{MaximizedPlayer, MaximizedView};
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::artwork::ArtworkCache;
use crate::collection::test_support::{connect_library, wait_until};
use crate::media_session::{MediaSession, MprisSink};
use crate::now_playing::test_support::{advance_and_draw, draw, make_tracks};
use crate::playback::notification_tests::count_notifications;
use crate::playback::{PlaybackSource, Player};
use crate::shell::RootView;
use crate::window_chrome::TitleBarMode;

struct Fixture {
    player: Entity<Player>,
    state: Entity<MaximizedPlayer>,
    server: FakeTidal,
}

fn open_root<'a>(
    cx: &'a mut TestAppContext,
    playing: &[u64],
) -> (Fixture, &'a mut VisualTestContext) {
    open_root_in(cx, playing, TitleBarMode::Native)
}

fn open_root_in<'a>(
    cx: &'a mut TestAppContext,
    playing: &[u64],
    mode: TitleBarMode,
) -> (Fixture, &'a mut VisualTestContext) {
    let server = connect_library(cx, |_| {});
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_theme(DEFAULT_THEME, cx);
        cx.set_global(ArtworkCache::default());
    });
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    if !playing.is_empty() {
        let source = PlaybackSource {
            kind: "playlist".into(),
            id: "p".into(),
            name: "Road".into(),
        };
        let tracks = make_tracks(playing);
        player.update(cx, |player, cx| player.play_queue(tracks, 0, source, cx));
    }
    cx.update(|cx| {
        MaximizedPlayer::init(player.clone(), cx);
        crate::video::VideoPlayer::init(player.clone(), cx);
    });
    let state = cx.update(|cx| MaximizedPlayer::global(cx));
    let root_player = player.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let root = cx.new(|cx| RootView::new(true, mode, root_player, window, cx));
        Root::new(root, window, cx)
    });
    cx.simulate_resize(size(px(1270.), px(800.)));
    draw(cx);
    (
        Fixture {
            player,
            state,
            server,
        },
        cx,
    )
}

fn open(fixture: &Fixture, cx: &mut VisualTestContext) {
    fixture
        .state
        .update(cx, |state, cx| state.set_open(true, cx));
    draw(cx);
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("no {selector}"));
    cx.simulate_click(bounds.center(), Modifiers::default());
    draw(cx);
}

fn is_fullscreen(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| window.is_fullscreen())
}

fn is_open(fixture: &Fixture, cx: &mut VisualTestContext) -> bool {
    fixture.state.read_with(cx, |state, _| state.is_open())
}

#[gpui_kit::test]
fn opening_enters_window_fullscreen_and_closing_leaves_it(cx: &mut TestAppContext) {
    let (fixture, cx) = open_root(cx, &[1]);
    assert!(!is_fullscreen(cx));
    assert!(cx.debug_bounds("maximized-player").is_none());

    open(&fixture, cx);
    assert!(is_fullscreen(cx));
    assert!(cx.debug_bounds("maximized-player").is_some());

    fixture
        .state
        .update(cx, |state, cx| state.set_open(false, cx));
    draw(cx);
    assert!(!is_fullscreen(cx));
    assert!(cx.debug_bounds("maximized-player").is_none());
}

#[gpui_kit::test]
fn closing_leaves_fullscreen_even_when_the_window_was_fullscreen_before(cx: &mut TestAppContext) {
    let (fixture, cx) = open_root(cx, &[1]);
    cx.update(|window, _| window.toggle_fullscreen());
    open(&fixture, cx);
    assert!(is_fullscreen(cx));

    fixture
        .state
        .update(cx, |state, cx| state.set_open(false, cx));
    draw(cx);
    assert!(!is_fullscreen(cx));
}

#[gpui_kit::test]
fn nothing_opens_without_a_track_and_losing_the_track_closes(cx: &mut TestAppContext) {
    let (fixture, cx) = open_root(cx, &[]);
    open(&fixture, cx);
    assert!(!is_open(&fixture, cx));
    assert!(!is_fullscreen(cx));

    start_playing(&fixture, cx);
    open(&fixture, cx);
    assert!(is_open(&fixture, cx));
    fixture
        .player
        .update(cx, |player, cx| player.end_session(cx));
    draw(cx);
    assert!(!is_open(&fixture, cx));
    assert!(!is_fullscreen(cx));
}

fn start_playing(fixture: &Fixture, cx: &mut VisualTestContext) {
    let source = PlaybackSource {
        kind: "playlist".into(),
        id: "p".into(),
        name: "Road".into(),
    };
    let tracks = make_tracks(&[1]);
    fixture
        .player
        .update(cx, |player, cx| player.play_queue(tracks, 0, source, cx));
    draw(cx);
}

#[gpui_kit::test]
fn sleep_is_held_while_playing_and_the_screen_only_while_open(cx: &mut TestAppContext) {
    use crate::idle_inhibition::IdleInhibition;

    let held = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            (
                IdleInhibition::is_sleep_held(cx),
                IdleInhibition::is_screen_held(cx),
            )
        })
    };
    let (fixture, cx) = open_root(cx, &[1]);
    fixture.player.update(cx, |player, cx| player.pause(cx));
    assert_eq!(held(cx), (false, false));
    fixture.player.update(cx, |player, cx| player.resume(cx));
    assert_eq!(held(cx), (true, false));
    open(&fixture, cx);
    assert_eq!(held(cx), (true, true));
    fixture.player.update(cx, |player, cx| player.pause(cx));
    assert_eq!(held(cx), (false, false));
    fixture.player.update(cx, |player, cx| player.resume(cx));
    assert_eq!(held(cx), (true, true));
    fixture
        .state
        .update(cx, |state, cx| state.set_open(false, cx));
    assert_eq!(held(cx), (true, false));
}

struct NullSink;

impl MprisSink for NullSink {
    fn send(&self, _: sone_services::mpris::MprisCommand) {}
}

#[gpui_kit::test]
fn an_mpris_set_fullscreen_request_opens_and_closes_the_player(cx: &mut TestAppContext) {
    let (fixture, cx) = open_root(cx, &[1]);
    let (requests, receiver) = tokio::sync::mpsc::unbounded_channel();
    let player = fixture.player.clone();
    let _session =
        cx.update(|_, cx| MediaSession::with_sink(Box::new(NullSink), receiver, player, cx));

    requests
        .send(MprisRequest::SetFullscreen { fullscreen: true })
        .unwrap();
    wait_until(cx, |cx| {
        draw(cx);
        cx.debug_bounds("maximized-player").is_some()
    });
    assert!(is_fullscreen(cx));

    requests
        .send(MprisRequest::SetFullscreen { fullscreen: false })
        .unwrap();
    wait_until(cx, |cx| {
        draw(cx);
        cx.debug_bounds("maximized-player").is_none()
    });
    assert!(!is_fullscreen(cx));
}

#[gpui_kit::test]
fn a_polled_position_does_not_notify_the_whole_view(cx: &mut TestAppContext) {
    let (fixture, cx) = open_root(cx, &[1]);
    let player = fixture.player.clone();
    let (view, cx) =
        cx.add_window_view(|window, cx| MaximizedView::new(player.clone(), window, cx));

    let count = count_notifications(&view, cx, |cx| {
        player.update(cx, |player, cx| player.apply_polled_position(2., cx));
    });

    assert_eq!(count, 0);
}
