use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use fake_tidal::{FakeMedia, FakeTidal};
use gpui_kit::base::Root;
use gpui_kit::{px, size, AppContext, Entity, Modifiers, TestAppContext, VisualTestContext};
use serde_json::json;
use sone_audio::signal_path::SignalPath;
use tokio::sync::mpsc::UnboundedSender;

use super::flow::signal_summary;
use super::{SignalPathPanel, SignalPathSource};
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::artwork::ArtworkCache;
use crate::collection::test_support::{connect_library, serve_next_preview_stream, wait_until};
use crate::maximized_player::MaximizedPlayer;
use crate::now_playing::test_support::{draw, make_tracks};
use crate::playback::{AudioEvent, PlaybackSource, Player};
use crate::shell::RootView;
use crate::toast::{ToastKind, Toaster};
use crate::window_chrome::TitleBarMode;

struct Fixture {
    player: Entity<Player>,
    panel: Entity<SignalPathPanel>,
    events: UnboundedSender<AudioEvent>,
    _server: FakeTidal,
}

fn path_json(over: serde_json::Value) -> String {
    let mut path = json!({
        "backend": "DirectAlsa", "decodedFormat": "S24_32LE", "decodedRate": 96000,
        "decodedChannels": 2, "outputFormat": "S24_32LE", "outputRate": 96000,
        "outputChannels": 2, "outputDevice": null, "exclusiveMode": true,
        "bitPerfect": true, "volumeNormalization": false, "userVolume": 1.0,
        "normGainFactor": 1.0, "resampledFrom": null, "resampledTo": null,
        "promotedFrom": null, "promotedTo": null, "formatFallbackFrom": null,
        "formatFallbackTo": null, "dac": null, "osMixer": null,
    });
    for (key, value) in over.as_object().unwrap() {
        path[key] = value.clone();
    }
    path.to_string()
}

fn open_root(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    let server = connect_library(cx, |_| {});
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_theme(DEFAULT_THEME, cx);
        cx.set_global(ArtworkCache::default());
    });
    let (events, receiver) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(receiver, 1., "LOSSLESS".into(), false, cx));
    let fixture_player = player.clone();
    let mut tracks = make_tracks(&[1]);
    tracks[0].audio_quality = Some("LOSSLESS".into());
    let source = PlaybackSource {
        kind: "playlist".into(),
        id: "p".into(),
        name: "Road".into(),
    };
    player.update(cx, |player, cx| player.play_queue(tracks, 0, source, cx));
    cx.update(|cx| {
        MaximizedPlayer::init(player.clone(), cx);
        crate::video::VideoPlayer::init(player.clone(), cx);
    });
    let panel = cx.update(|cx| SignalPathPanel::global(cx));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let root = cx.new(|cx| RootView::new(true, TitleBarMode::Native, player, window, cx));
        Root::new(root, window, cx)
    });
    cx.simulate_resize(size(px(1270.), px(800.)));
    draw(cx);
    (
        Fixture {
            player: fixture_player,
            panel,
            events,
            _server: server,
        },
        cx,
    )
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("no {selector}"));
    cx.simulate_click(bounds.center(), Modifiers::default());
    draw(cx);
}

fn is_open(fixture: &Fixture, cx: &mut VisualTestContext) -> bool {
    fixture.panel.read_with(cx, |panel, _| panel.is_open())
}

fn push_event(fixture: &Fixture, payload: String, cx: &mut VisualTestContext) {
    fixture
        .events
        .send(AudioEvent::Pipeline {
            name: "signal-path-changed".into(),
            payload,
        })
        .unwrap();
    cx.run_until_parked();
    draw(cx);
}

#[gpui_kit::test]
fn the_quality_badge_opens_the_panel_and_the_close_button_closes_it(cx: &mut TestAppContext) {
    let (fixture, cx) = open_root(cx);
    assert!(cx.debug_bounds("signal-path").is_none());
    click(cx, "quality-badge");
    assert!(is_open(&fixture, cx));
    assert!(cx.debug_bounds("signal-path-compact").is_some());
    click(cx, "signal-path-close");
    assert!(!is_open(&fixture, cx));
}

#[gpui_kit::test]
fn a_click_outside_the_panel_closes_it_and_one_inside_does_not(cx: &mut TestAppContext) {
    let (fixture, cx) = open_root(cx);
    click(cx, "quality-badge");
    let panel = cx.debug_bounds("signal-path-panel").unwrap();
    cx.simulate_click(panel.center(), Modifiers::default());
    draw(cx);
    assert!(is_open(&fixture, cx));
    cx.simulate_click(gpui_kit::point(px(5.), px(5.)), Modifiers::default());
    draw(cx);
    assert!(!is_open(&fixture, cx));
}

#[gpui_kit::test]
fn a_click_outside_the_panel_does_not_reach_the_page_below(cx: &mut TestAppContext) {
    let (fixture, cx) = open_root(cx);
    click(cx, "quality-badge");
    click(cx, "quality-badge");
    assert!(!is_open(&fixture, cx));
}

#[gpui_kit::test]
fn escape_closes_the_panel_before_the_maximized_player(cx: &mut TestAppContext) {
    let (fixture, cx) = open_root(cx);
    cx.update(|_, cx| {
        MaximizedPlayer::global(cx).update(cx, |state, cx| state.set_open(true, cx));
    });
    draw(cx);
    click(cx, "quality-badge");
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert!(!is_open(&fixture, cx));
    assert!(cx.update(|_, cx| MaximizedPlayer::global(cx).read(cx).is_open()));
}

#[gpui_kit::test]
fn the_full_path_opens_and_back_returns_and_closing_resets_it(cx: &mut TestAppContext) {
    let (fixture, cx) = open_root(cx);
    click(cx, "quality-badge");
    click(cx, "signal-path-expand");
    assert!(cx.debug_bounds("signal-path-diagram").is_some());
    click(cx, "signal-path-back");
    assert!(cx.debug_bounds("signal-path-compact").is_some());
    click(cx, "signal-path-expand");
    click(cx, "signal-path-close");
    click(cx, "quality-badge");
    assert!(cx.debug_bounds("signal-path-compact").is_some());
    assert!(!fixture.panel.read_with(cx, |panel, _| panel.is_expanded()));
}

#[gpui_kit::test]
fn backend_events_update_the_open_panel_live(cx: &mut TestAppContext) {
    let (fixture, cx) = open_root(cx);
    push_event(&fixture, path_json(json!({})), cx);
    click(cx, "quality-badge");
    click(cx, "signal-path-expand");
    let pristine = cx.debug_bounds("signal-path-verdict-line").unwrap();

    push_event(
        &fixture,
        path_json(json!({ "resampledFrom": 192000, "resampledTo": 96000 })),
        cx,
    );
    let changed = cx.debug_bounds("signal-path-verdict-line").unwrap();
    assert_ne!(pristine.size.width, changed.size.width);
    let has_path = fixture.panel.read_with(cx, |panel, _| {
        panel.path().and_then(|path| path.resampled_from) == Some(192000)
    });
    assert!(has_path);
}

#[gpui_kit::test]
fn the_open_panel_refreshes_at_once_and_every_two_seconds_until_closed(cx: &mut TestAppContext) {
    let (fixture, cx) = open_root(cx);
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&calls);
    cx.update(|_, cx| {
        cx.set_global(SignalPathSource(Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
            serde_json::from_str::<SignalPath>(&path_json(json!({}))).unwrap()
        })));
    });
    click(cx, "quality-badge");
    cx.run_until_parked();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    cx.executor().advance_clock(Duration::from_millis(2100));
    cx.run_until_parked();
    assert_eq!(calls.load(Ordering::SeqCst), 2);

    click(cx, "signal-path-close");
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert!(!is_open(&fixture, cx));
}

#[gpui_kit::test]
fn the_compact_view_lists_the_mode_flags(cx: &mut TestAppContext) {
    let (fixture, cx) = open_root(cx);
    push_event(&fixture, path_json(json!({})), cx);
    click(cx, "quality-badge");
    assert!(cx.debug_bounds("signal-path-flags").is_some());
}

#[gpui_kit::test]
fn the_cable_captions_stand_clear_of_the_nodes_and_the_legend(cx: &mut TestAppContext) {
    let (fixture, cx) = open_root(cx);
    let path = json!({
        "backend": "PipeWire", "bitPerfect": false, "exclusiveMode": false,
        "outputRate": 48000, "outputFormat": "S32LE", "userVolume": 0.5,
        "resampledFrom": 96000, "resampledTo": 48000,
    });
    push_event(&fixture, path_json(path), cx);
    click(cx, "quality-badge");
    click(cx, "signal-path-expand");
    cx.executor().advance_clock(Duration::from_secs(1));
    draw(cx);
    let nodes = ["TIDAL", "DECODE", "MIX", "DAC"].map(|title| {
        cx.debug_bounds(format!("signal-node-{title}").leak())
            .unwrap()
    });
    let legend = cx.debug_bounds("signal-legend").unwrap();

    let captions = fixture.panel.read_with(cx, |panel, _| {
        signal_summary(panel.path(), None, None)
            .flow
            .cables
            .into_iter()
            .map(|cable| cable.caption)
            .collect::<Vec<_>>()
    });

    for caption in captions {
        let bounds = cx
            .debug_bounds(format!("signal-caption-{caption}").leak())
            .unwrap();
        let is_below_nodes = nodes.iter().all(|node| bounds.top() >= node.bottom());
        assert!(is_below_nodes, "{caption}: {bounds:?} {nodes:?}");
        assert!(
            bounds.bottom() <= legend.top(),
            "{caption}: {bounds:?} {legend:?}"
        );
    }
}

#[gpui_kit::test]
fn the_artist_stands_on_the_line_of_the_title(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_root(cx);
    click(cx, "quality-badge");
    click(cx, "signal-path-expand");

    let title = cx.debug_bounds("signal-path-track").unwrap();
    let artist = cx.debug_bounds("signal-path-artist").unwrap();

    assert_eq!(artist.top(), title.top());
    assert_eq!(artist.left(), title.right());
}

fn play_preview(fixture: &Fixture, cx: &mut VisualTestContext) {
    let media = FakeMedia {
        is_preview: true,
        ..FakeMedia::generate(2)
    };
    fixture._server.state().media.insert(2, media);
    serve_next_preview_stream(&fixture._server, "FULL_REQUIRES_SUBSCRIPTION");
    let source = PlaybackSource {
        kind: "playlist".into(),
        id: "p".into(),
        name: "Road".into(),
    };
    fixture.player.update(cx, |player, cx| {
        player.play_queue(make_tracks(&[2]), 0, source, cx)
    });
    wait_until(cx, |cx| {
        fixture
            .player
            .read_with(cx, |player, _| player.is_stream_resolved())
    });
    let generation = fixture
        .player
        .read_with(cx, |player, _| player.play_generation());
    let result = Ok(());
    let event = AudioEvent::PlayStarted { generation, result };
    fixture.events.send(event).unwrap();
    cx.run_until_parked();
    draw(cx);
}

#[gpui_kit::test]
fn a_subscription_preview_is_noted_in_both_views_and_offers_the_subscription_page(
    cx: &mut TestAppContext,
) {
    let (fixture, cx) = open_root(cx);
    click(cx, "quality-badge");
    assert!(cx.debug_bounds("signal-path-preview-note").is_none());
    click(cx, "signal-path-close");

    play_preview(&fixture, cx);

    click(cx, "quality-badge");
    assert!(cx.debug_bounds("signal-path-preview-note").is_some());
    click(cx, "signal-path-expand");
    cx.run_until_parked();
    draw(cx);
    assert!(cx.debug_bounds("signal-path-preview-note").is_some());
    let messages = cx.update(|_, cx| Toaster::global(cx).read(cx).messages());
    assert_eq!(
        messages,
        [(
            ToastKind::Error,
            "Your TIDAL subscription isn't active, so only 30-second previews will play."
                .to_string()
        )]
    );
    click(cx, "toast-action-0");
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://account.tidal.com/subscription")
    );
}
