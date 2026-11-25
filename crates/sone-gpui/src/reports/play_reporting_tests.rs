use tidal_client::settings::Settings;

use super::worker_tests::{make_play, start, wait_until_stored};
use super::ReportCommand;

#[tokio::test]
async fn turning_play_reports_off_drops_the_play_in_progress() {
    let fixture = start(Settings::default()).await;
    let started = ReportCommand::Started(make_play(true));
    fixture.commands.send(started).unwrap();
    wait_until_stored(&fixture, 1).await;

    let off_command = ReportCommand::SetPlayReporting(false);
    fixture.commands.send(off_command).unwrap();
    fixture.settle().await;

    assert_eq!(fixture.store.offline_play_count().unwrap(), 0);
}

#[tokio::test]
async fn plays_are_reported_only_while_play_reports_are_on() {
    let fixture = start(Settings::default()).await;
    let off_command = ReportCommand::SetPlayReporting(false);
    fixture.commands.send(off_command).unwrap();
    let started = ReportCommand::Started(make_play(true));
    fixture.commands.send(started).unwrap();
    fixture.settle().await;
    assert_eq!(fixture.store.offline_play_count().unwrap(), 0);

    let on_command = ReportCommand::SetPlayReporting(true);
    fixture.commands.send(on_command).unwrap();
    let started = ReportCommand::Started(make_play(true));
    fixture.commands.send(started).unwrap();
    wait_until_stored(&fixture, 1).await;
}

#[tokio::test]
async fn the_discord_commands_reach_the_presence() {
    let fixture = start(Settings::default()).await;

    for command in [
        ReportCommand::SetDiscordStatusText("Listening".into()),
        ReportCommand::SetDiscordEnabled(true),
        ReportCommand::SetDiscordEnabled(false),
    ] {
        fixture.commands.send(command).unwrap();
    }
    fixture.settle().await;

    assert_eq!(
        fixture.discord.labels(),
        ["status Listening", "connect", "disconnect"]
    );
}
