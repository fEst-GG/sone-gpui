use gpui_kit::TestAppContext;
use tokio::sync::mpsc::unbounded_channel;

use super::setter_tests::{open, read_stored, Fixture};
use crate::backend::AppState;
use crate::collection::test_support::wait_until;
use crate::reports::test_support::RecordingSink;
use crate::reports::PlayReports;

pub(super) fn watch_reports(fixture: &Fixture, cx: &mut TestAppContext) -> RecordingSink {
    let sink = RecordingSink::default();
    let (_, notices) = unbounded_channel();
    let player = fixture.player.clone();
    let recorded = sink.clone();
    cx.update(|cx| {
        let reports = PlayReports::with_sink(Box::new(recorded), notices, player, cx);
        PlayReports::activate(reports, cx);
    });
    sink
}

#[gpui_kit::test]
fn the_play_reports_setting_is_saved_before_the_reporter_hears_of_it(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    let sink = watch_reports(&fixture, cx);
    assert!(read_stored(cx).report_plays);

    fixture
        .settings
        .update(cx, |settings, cx| settings.set_report_plays(false, cx));

    wait_until(cx, |_| sink.labels.borrow().len() == 1);
    assert!(!read_stored(cx).report_plays);
    assert_eq!(sink.take(), ["reporting false"]);
    assert_eq!(fixture.events.borrow().as_slice(), [["report_plays"]]);
}

#[gpui_kit::test]
fn a_play_reports_setting_that_could_not_be_saved_is_not_applied(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    let sink = watch_reports(&fixture, cx);
    let path = cx.update(|_, cx| AppState::global(cx).settings_file.path().to_path_buf());
    std::fs::write(&path, b"SONE\x01 foreign").unwrap();

    fixture
        .settings
        .update(cx, |settings, cx| settings.set_report_plays(false, cx));

    wait_until(cx, |cx| {
        cx.update(|_, cx| {
            crate::toast::Toaster::global(cx)
                .read(cx)
                .messages()
                .iter()
                .any(|(_, message)| message == "Settings were not saved")
        })
    });
    assert!(sink.take().is_empty());
}

#[gpui_kit::test]
fn the_discord_settings_are_saved_and_then_reach_the_presence(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    let sink = watch_reports(&fixture, cx);

    fixture.settings.update(cx, |settings, cx| {
        settings.set_discord_status_text("Listening", cx);
        settings.set_discord_rpc(true, cx);
    });

    wait_until(cx, |_| sink.labels.borrow().len() == 2);
    let stored = read_stored(cx);
    assert_eq!(stored.discord_status_text, "Listening");
    assert!(stored.discord_rpc);
    assert_eq!(sink.take(), ["discord text Listening", "discord true"]);
}
