use fake_tidal::Fault;
use gpui_kit::{AppContext, TestAppContext};
use tokio::sync::mpsc::unbounded_channel;

use super::{RootView, Screen};
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::artwork::ArtworkCache;
use crate::collection::test_support::{connect_library, wait_until};
use crate::playback::Player;
use crate::reports::test_support::RecordingSink;
use crate::reports::PlayReports;
use crate::window_chrome::TitleBarMode;

fn open_root(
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
