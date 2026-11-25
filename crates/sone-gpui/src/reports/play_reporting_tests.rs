use tidal_client::settings::Settings;

use super::worker_tests::{make_play, start, wait_until_stored};
use super::ReportCommand;

#[tokio::test]
async fn turning_play_reports_off_drops_the_play_in_progress() {
    let fixture = start(Settings::default()).await;
    let started = ReportCommand::Started(make_play(true));
    fixture.commands.send(started).unwrap();
    wait_until_stored(&fixture, 1).await;

    let disabled = ReportCommand::SetPlayReporting(false);
    fixture.commands.send(disabled).unwrap();
    fixture.settle().await;

    assert_eq!(fixture.store.offline_play_count().unwrap(), 0);
}

#[tokio::test]
async fn plays_are_reported_only_while_play_reports_are_on() {
    let fixture = start(Settings::default()).await;
    let disabled = ReportCommand::SetPlayReporting(false);
    fixture.commands.send(disabled).unwrap();
    let started = ReportCommand::Started(make_play(true));
    fixture.commands.send(started).unwrap();
    fixture.settle().await;
    assert_eq!(fixture.store.offline_play_count().unwrap(), 0);

    let enabled = ReportCommand::SetPlayReporting(true);
    fixture.commands.send(enabled).unwrap();
    let started = ReportCommand::Started(make_play(true));
    fixture.commands.send(started).unwrap();
    wait_until_stored(&fixture, 1).await;
}
