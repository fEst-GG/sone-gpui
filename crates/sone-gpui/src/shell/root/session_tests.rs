use fake_tidal::Fault;
use gpui_kit::{AppContext, TestAppContext};
use tokio::sync::mpsc::unbounded_channel;

use super::{RootView, Screen};
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::artwork::pipeline_tests::wait_for_image;
use crate::artwork::ArtworkCache;
use crate::collection::test_support::{connect_library, wait_until};
use crate::lyrics::test_support::seed_cached_lyrics;
use crate::maximized_player::MaximizedPlayer;
use crate::mini_player::MiniPlayer;
use crate::now_playing::test_support::make_tracks;
use crate::now_playing::Drawer;
use crate::playback::{PlaybackSource, Player};
use crate::reports::test_support::RecordingSink;
use crate::reports::PlayReports;
use crate::save_for_later::SavedForLater;
use crate::window_chrome::TitleBarMode;

pub(super) fn open_root(
    cx: &mut TestAppContext,
) -> (
    gpui_kit::Entity<RootView>,
    RecordingSink,
    gpui_kit::Entity<PlayReports>,
    &mut gpui_kit::VisualTestContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_theme(DEFAULT_THEME, cx);
        cx.set_global(ArtworkCache::default());
    });
    let (_, events) = unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    cx.update(|cx| crate::settings::AppSettings::init(player.clone(), cx));
    let sink = RecordingSink::default();
    let (_notices, receiver) = unbounded_channel();
    let reports = cx
        .update(|cx| PlayReports::with_sink(Box::new(sink.clone()), receiver, player.clone(), cx));
    let (root, cx) = cx.add_window_view(|window, cx| {
        RootView::new(true, TitleBarMode::Native, player, window, cx)
    });
    (root, sink, reports, cx)
}

#[gpui_kit::test]
fn a_rejected_session_ends_the_reports_without_signing_out(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.fail_next("GET", "sessions", Fault::Status(403, "{}".into()));
    let (root, sink, _reports, cx) = open_root(cx);

    wait_until(cx, |cx| {
        root.read_with(cx, |root, _| matches!(root.screen, Screen::Login(_)))
    });

    let labels = sink.take();
    assert_eq!(labels.first().map(String::as_str), Some("session ended"));
    assert!(!labels.iter().any(|label| label == "signed out"));
}

#[gpui_kit::test]
fn signing_out_signs_the_reports_out(cx: &mut TestAppContext) {
    connect_library(cx, |_| {});
    let (root, sink, _reports, cx) = open_root(cx);

    root.update(cx, |root, cx| root.sign_out(cx));
    wait_until(cx, |cx| {
        root.read_with(cx, |root, _| matches!(root.screen, Screen::Login(_)))
    });

    let labels = sink.take();
    assert_eq!(labels.first().map(String::as_str), Some("signed out"));
    assert!(!labels.iter().any(|label| label == "session ended"));
}

#[gpui_kit::test]
fn signing_out_forgets_the_decoded_covers(cx: &mut TestAppContext) {
    let _server = connect_library(cx, |_| {});
    let url = "https://resources.tidal.com/images/aa/bb/320x320.jpg";
    let (root, _sink, _reports, cx) = open_root(cx);
    wait_for_image(cx, url);

    root.update(cx, |root, cx| root.sign_out(cx));
    wait_until(cx, |cx| {
        root.read_with(cx, |root, _| matches!(root.screen, Screen::Login(_)))
    });

    assert!(!cx.update(|_, cx| cx.global::<ArtworkCache>().has_ready(&url.into())));
}

#[gpui_kit::test]
fn signing_out_closes_the_settings_sheet(cx: &mut TestAppContext) {
    connect_library(cx, |_| {});
    let (root, _sink, _reports, cx) = open_root(cx);
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(800.)));
    let layout = root.read_with(cx, |root, _| match &root.screen {
        Screen::Library(layout) => layout.clone(),
        Screen::Login(_) => panic!("the signed-in session starts in the library"),
    });
    layout.update(cx, |layout, cx| {
        layout.open_entry_view(crate::header::MenuEntry::Settings, cx)
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("settings-sheet").is_some());

    root.update(cx, |root, cx| root.sign_out(cx));
    wait_until(cx, |cx| {
        root.read_with(cx, |root, _| matches!(root.screen, Screen::Login(_)))
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert!(cx.debug_bounds("settings-sheet").is_none());
}

#[gpui_kit::test]
fn a_rejected_session_closes_the_player_surfaces_and_forgets_the_lyrics(cx: &mut TestAppContext) {
    let _server = connect_library(cx, |_| {});
    let (root, _sink, _reports, cx) = open_root(cx);
    let player = root.read_with(cx, |root, _| root.player.clone());
    let source = PlaybackSource {
        kind: "playlist".into(),
        id: "p".into(),
        name: "Road".into(),
    };
    player.update(cx, |player, cx| {
        player.play_queue(make_tracks(&[1]), 0, source, cx)
    });
    let chain = cx.update(|_, cx| {
        MaximizedPlayer::init(player.clone(), cx);
        crate::video::VideoPlayer::init(player.clone(), cx);
        MiniPlayer::init(player.clone(), cx);
        Drawer::global(cx).update(cx, |drawer, cx| drawer.toggle(cx));
        MaximizedPlayer::global(cx).update(cx, |state, cx| state.set_open(true, cx));
        crate::video::VideoPlayer::open_global(make_tracks(&[9]).remove(0), cx);
        seed_cached_lyrics(cx)
    });
    wait_until(cx, |_| chain.read_cached(1, Default::default()).is_some());

    root.update(cx, |root, cx| root.reject_session(cx));
    wait_until(cx, |cx| {
        root.read_with(cx, |root, _| matches!(root.screen, Screen::Login(_)))
    });

    cx.update(|_, cx| {
        assert!(!Drawer::global(cx).read(cx).is_open());
        assert!(!MaximizedPlayer::global(cx).read(cx).is_open());
        assert!(!crate::video::VideoPlayer::global(cx).read(cx).is_open());
    });
    assert!(chain.read_cached(1, Default::default()).is_none());
}

#[gpui_kit::test]
fn a_rejected_session_keeps_the_mini_player(cx: &mut TestAppContext) {
    let _server = connect_library(cx, |_| {});
    let (root, _sink, _reports, cx) = open_root(cx);
    let player = root.read_with(cx, |root, _| root.player.clone());
    let source = PlaybackSource {
        kind: "playlist".into(),
        id: "p".into(),
        name: "Road".into(),
    };
    player.update(cx, |player, cx| {
        player.play_queue(make_tracks(&[1]), 0, source, cx)
    });
    cx.update(|_, cx| {
        MaximizedPlayer::init(player.clone(), cx);
        crate::video::VideoPlayer::init(player.clone(), cx);
        MiniPlayer::init(player.clone(), cx);
        MiniPlayer::global(cx).update(cx, |mini, cx| mini.open(cx));
    });

    root.update(cx, |root, cx| root.reject_session(cx));
    wait_until(cx, |cx| {
        root.read_with(cx, |root, _| matches!(root.screen, Screen::Login(_)))
    });

    assert!(cx.update(|_, cx| MiniPlayer::global(cx).read(cx).is_open()));
}

#[gpui_kit::test]
fn signing_out_forgets_the_saved_for_later_items(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().save_for_later("albums", 7);
    let (root, _sink, _reports, cx) = open_root(cx);
    wait_until(cx, |cx| {
        cx.update(|_, cx| SavedForLater::global(cx).read(cx).count()) == 1
    });

    root.update(cx, |root, cx| root.sign_out(cx));
    wait_until(cx, |cx| {
        root.read_with(cx, |root, _| matches!(root.screen, Screen::Login(_)))
    });

    assert!(!cx.update(|_, cx| SavedForLater::global(cx).read(cx).is_loaded()));
}
