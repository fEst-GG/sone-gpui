use fake_tidal::FakeTidal;
use gpui_kit::base::Root;
use gpui_kit::{px, size, AppContext, Entity, TestAppContext, VisualTestContext};
use serde_json::json;
use tidal_client::tidal_api::TidalTrack;

use super::Drawer;
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::artwork::ArtworkCache;
use crate::collection::test_support::{connect_library, serve_next_stream};
use crate::playback::{PlaybackSource, Player};
use crate::shell::{Layout, RootView};
use crate::window_chrome::TitleBarMode;

pub(in crate::now_playing) struct Fixture {
    pub(in crate::now_playing) layout: Entity<Layout>,
    pub(in crate::now_playing) player: Entity<Player>,
    pub(in crate::now_playing) server: FakeTidal,
}

pub(in crate::now_playing) fn make_tracks(ids: &[u64]) -> Vec<TidalTrack> {
    ids.iter()
        .map(|id| {
            serde_json::from_value(json!({
                "id": id,
                "title": format!("Song {id}"),
                "duration": 180,
                "artist": { "id": 500 + id, "name": format!("Artist {id}") },
                "album": { "id": 900 + id, "title": format!("Album {id}"), "cover": "a-b-c" },
            }))
            .unwrap()
        })
        .collect()
}

pub(in crate::now_playing) fn draw(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
}

pub(in crate::now_playing) fn open_layout<'a>(
    cx: &'a mut TestAppContext,
    playing: &[u64],
) -> (Fixture, &'a mut VisualTestContext) {
    open_layout_with(cx, make_tracks(playing))
}

pub(in crate::now_playing) fn open_layout_with(
    cx: &mut TestAppContext,
    playing: Vec<TidalTrack>,
) -> (Fixture, &mut VisualTestContext) {
    let server = connect_library(cx, |_| {});
    open_layout_on(cx, server, playing)
}

pub(in crate::now_playing) fn open_layout_on(
    cx: &mut TestAppContext,
    server: FakeTidal,
    playing: Vec<TidalTrack>,
) -> (Fixture, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_theme(DEFAULT_THEME, cx);
        cx.set_global(ArtworkCache::default());
    });
    for _ in 0..6 {
        serve_next_stream(&server);
    }
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    if !playing.is_empty() {
        let source = PlaybackSource {
            kind: "playlist".into(),
            id: "p".into(),
            name: "Road".into(),
        };
        player.update(cx, |player, cx| player.play_queue(playing, 0, source, cx));
    }
    let layout = cx.new(|cx| Layout::without_network(player.clone(), cx));
    let root = layout.clone();
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(root, window, cx));
    cx.simulate_resize(size(px(1200.), px(800.)));
    draw(cx);
    let fixture = Fixture {
        layout,
        player,
        server,
    };
    (fixture, cx)
}

pub(in crate::now_playing) fn is_open(cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| Drawer::global(cx).read(cx).is_open())
}

pub(in crate::now_playing) fn open_root(
    cx: &mut TestAppContext,
    mode: TitleBarMode,
) -> &mut VisualTestContext {
    let server = connect_library(cx, |_| {});
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_theme(DEFAULT_THEME, cx);
        cx.set_global(ArtworkCache::default());
    });
    serve_next_stream(&server);
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    let source = PlaybackSource {
        kind: "playlist".into(),
        id: "p".into(),
        name: "Road".into(),
    };
    player.update(cx, |player, cx| {
        player.play_queue(make_tracks(&[1]), 0, source, cx)
    });
    let (_, cx) = cx.add_window_view(|window, cx| {
        let root = cx.new(|cx| RootView::new(true, mode, player, window, cx));
        Root::new(root, window, cx)
    });
    cx.simulate_resize(size(px(1200.), px(800.)));
    draw(cx);
    cx.update(|_, cx| cx.set_global(FakeServerGuard(server)));
    cx
}

struct FakeServerGuard(#[allow(dead_code)] FakeTidal);

impl gpui_kit::Global for FakeServerGuard {}
