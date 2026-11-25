mod controls;
mod details;
mod input;
mod layouts;
mod window;

use fake_tidal::FakeTidal;
use gpui_kit::base::Root;
use gpui_kit::{AppContext, Bounds, Entity, TestAppContext, VisualTestContext};
use tokio::sync::mpsc::unbounded_channel;

use super::geometry::PREFERENCE_KEY;
use super::view::MiniView;
use super::MiniPlayer;
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::artwork::ArtworkCache;
use crate::backend::AppState;
use crate::collection::test_support::{connect_library, serve_next_stream};
use crate::main_window::MainWindow;
use crate::maximized_player::MaximizedPlayer;
use crate::now_playing::test_support::{draw, make_tracks};
use crate::playback::{PlaybackSource, Player};
use crate::window_chrome::TitleBarMode;

pub(super) struct Fixture {
    pub(super) player: Entity<Player>,
    pub(super) mini: Entity<MiniPlayer>,
    _server: FakeTidal,
}

pub(super) fn open_fixture(cx: &mut TestAppContext, playing: &[u64]) -> Fixture {
    let server = connect_library(cx, |_| {});
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_theme(DEFAULT_THEME, cx);
        cx.set_global(ArtworkCache::default());
    });
    for _ in 0..4 {
        serve_next_stream(&server);
    }
    let (_, events) = unbounded_channel();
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
        MiniPlayer::init(player.clone(), cx);
    });
    let mini = cx.update(|cx| MiniPlayer::global(cx));
    Fixture {
        player,
        mini,
        _server: server,
    }
}

pub(super) fn toggle(fixture: &Fixture, cx: &mut TestAppContext) {
    fixture.mini.update(cx, |mini, cx| mini.toggle(cx));
    cx.run_until_parked();
}

pub(super) fn window_count(cx: &mut TestAppContext) -> usize {
    cx.update(|cx| cx.windows().len())
}

pub(super) fn window_bounds(
    fixture: &Fixture,
    cx: &mut TestAppContext,
) -> Bounds<gpui_kit::Pixels> {
    let handle = fixture.mini.read_with(cx, |mini, _| mini.handle.unwrap());
    cx.update(|cx| {
        handle
            .update(cx, |_, window, _| window.window_bounds().get_bounds())
            .unwrap()
    })
}

pub(super) fn view_of(fixture: &Fixture, cx: &mut TestAppContext) -> Entity<MiniView> {
    let handle = fixture.mini.read_with(cx, |mini, _| mini.handle.unwrap());
    cx.update(|cx| {
        handle
            .downcast::<Root>()
            .unwrap()
            .read(cx)
            .unwrap()
            .view()
            .clone()
            .downcast::<MiniView>()
            .unwrap()
    })
}

pub(super) fn saved_geometry(cx: &mut TestAppContext) -> Option<serde_json::Value> {
    cx.update(|cx| {
        AppState::global(cx)
            .collection
            .store()
            .preference(PREFERENCE_KEY)
    })
    .unwrap()
}

pub(super) fn visual_of(fixture: &Fixture, cx: &mut TestAppContext) -> VisualTestContext {
    let handle = fixture.mini.read_with(cx, |mini, _| mini.handle.unwrap());
    let mut visual = VisualTestContext::from_window(handle, cx);
    draw(&mut visual);
    visual
}

pub(super) fn current_id(fixture: &Fixture, cx: &gpui_kit::VisualTestContext) -> Option<u64> {
    fixture
        .player
        .read_with(cx, |player, _| player.current_track().map(|track| track.id))
}

pub(super) fn open_main_window(fixture: &Fixture, cx: &mut TestAppContext) {
    let player = fixture.player.clone();
    cx.update(|cx| {
        MainWindow::init(player, TitleBarMode::Native, true, cx);
        MainWindow::show(cx);
    });
    cx.run_until_parked();
}

pub(super) fn play_tracks(
    fixture: &Fixture,
    cx: &mut TestAppContext,
    tracks: serde_json::Value,
    source_kind: &str,
) {
    let tracks = serde_json::from_value(tracks).unwrap();
    let source = PlaybackSource {
        kind: source_kind.into(),
        id: "s".into(),
        name: "Source".into(),
    };
    fixture
        .player
        .update(cx, |player, cx| player.play_queue(tracks, 0, source, cx));
}
