mod behavior;
mod follow;
mod words;
mod wrapping;

use std::time::Instant;

use fake_tidal::{FakeTidal, Fault};
use gpui_kit::base::Root;
use gpui_kit::{px, size, AppContext, Entity, TestAppContext, VisualTestContext};
use serde_json::json;

use super::LyricsView;
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::artwork::ArtworkCache;
use crate::collection::test_support::{connect_library, serve_next_stream, wait_until};
use crate::now_playing::test_support::{draw, make_tracks};
use crate::playback::{PlaybackSource, Player};

pub(super) struct Harness {
    pub view: Entity<LyricsView>,
    pub player: Entity<Player>,
    pub server: FakeTidal,
}

pub(super) fn make_lyrics_body(
    lines: &[(f32, &str)],
    plain: Option<&str>,
    provider: Option<&str>,
    is_right_to_left: bool,
) -> String {
    let subtitles: Vec<String> = lines
        .iter()
        .map(|(time, text)| format!("[{:02}:{:05.2}] {text}", (time / 60.) as u32, time % 60.))
        .collect();
    json!({
        "lyricsProvider": provider,
        "lyrics": plain,
        "subtitles": (!lines.is_empty()).then(|| subtitles.join("\n")),
        "isRightToLeft": is_right_to_left,
    })
    .to_string()
}

pub(super) fn open_lyrics(
    cx: &mut TestAppContext,
    status: u16,
    body: String,
    width: f32,
    prepare: impl FnOnce(&mut TestAppContext, &FakeTidal),
) -> (Harness, &mut VisualTestContext) {
    let server = connect_library(cx, |_| {});
    prepare(cx, &server);
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_theme(DEFAULT_THEME, cx);
        crate::assets::register_fonts(cx).unwrap();
        cx.set_global(ArtworkCache::default());
    });
    for _ in 0..6 {
        serve_next_stream(&server);
        for track in [1, 2] {
            let path = format!("/tracks/{track}/lyrics");
            server.fail_next("GET", &path, Fault::Status(status, body.clone()));
        }
    }
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    let source = PlaybackSource {
        kind: "playlist".into(),
        id: "p".into(),
        name: "Road".into(),
    };
    player.update(cx, |player, cx| {
        player.play_queue(make_tracks(&[1, 2]), 0, source, cx)
    });
    cx.run_until_parked();
    player.update(cx, |player, cx| player.force_position(0., false, cx));
    let view_player = player.clone();
    let mut view = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let created = cx.new(|cx| LyricsView::new(view_player, cx));
        view = Some(created.clone());
        Root::new(created, window, cx)
    });
    cx.simulate_resize(size(px(width), px(800.)));
    draw(cx);
    let harness = Harness {
        view: view.unwrap(),
        player,
        server,
    };
    (harness, cx)
}

pub(super) fn make_selector(prefix: &str, index: usize) -> &'static str {
    Box::leak(format!("{prefix}-{index}").into_boxed_str())
}

pub(super) fn wait_for_content(cx: &mut VisualTestContext) {
    wait_until(cx, |cx| {
        draw(cx);
        cx.debug_bounds("lyrics-skeleton").is_none()
    });
    wait_until(cx, |cx| {
        draw(cx);
        cx.debug_bounds("lyrics-viewport").is_some()
            || cx.debug_bounds("drawer-empty").is_some()
            || cx.debug_bounds("lyrics-failed").is_some()
            || cx.debug_bounds("lyrics-plain").is_some()
    });
}

pub(super) fn play_at(harness: &Harness, position_secs: f32, cx: &mut VisualTestContext) {
    harness.player.update(cx, |player, cx| {
        player.force_position(position_secs, true, cx)
    });
    tick_at(harness, Instant::now(), cx);
}

pub(super) fn tick_at(harness: &Harness, now: Instant, cx: &mut VisualTestContext) {
    harness.view.update(cx, |view, cx| view.tick(now, cx));
    settle(harness, cx);
}

pub(super) fn settle(harness: &Harness, cx: &mut VisualTestContext) {
    draw(cx);
    harness.view.update(cx, |view, _| {
        view.animations
            .iter_mut()
            .for_each(|animation| animation.settle())
    });
    draw(cx);
}
