use std::time::Duration;

use gpui_kit::base::Root;
use gpui_kit::{AppContext, Entity, TestAppContext, VisualTestContext};
use tokio::sync::mpsc::unbounded_channel;

use super::sample::Sample;
use super::snap::SNAP_RELAY;
use super::DiscordTab;
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::backend::AppState;
use crate::collection::test_support::{open_library, wait_until};
use crate::now_playing::test_support::make_tracks;
use crate::playback::tests::make_source;
use crate::playback::Player;
use crate::reports::test_support::RecordingSink;
use crate::reports::PlayReports;
use crate::settings::AppSettings;
use crate::settings_sheet::tests::{click, draw};
use crate::settings_sheet::{SettingsSheet, TabId};

struct Fixture {
    tab: Entity<DiscordTab>,
    player: Entity<Player>,
    sink: RecordingSink,
}

fn start_services(
    cx: &mut TestAppContext,
    is_rpc_enabled: bool,
) -> (Entity<Player>, RecordingSink) {
    open_library(cx, |_| {});
    cx.update(|cx| {
        apply_theme(DEFAULT_THEME, cx);
        AppState::global(cx)
            .settings_file
            .update(move |settings| settings.discord_rpc = is_rpc_enabled)
            .unwrap();
    });
    let (_, events) = unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    cx.update(|cx| AppSettings::init(player.clone(), cx));
    let sink = RecordingSink::default();
    let (_, notices) = unbounded_channel();
    let recorded = sink.clone();
    let reporting_player = player.clone();
    cx.update(|cx| {
        let reports = PlayReports::with_sink(Box::new(recorded), notices, reporting_player, cx);
        PlayReports::activate(reports, cx);
    });
    (player, sink)
}

fn open_tab(
    cx: &mut TestAppContext,
    is_snap: bool,
    is_rpc_enabled: bool,
) -> (Fixture, &mut VisualTestContext) {
    let (player, sink) = start_services(cx, is_rpc_enabled);
    let tab_player = player.clone();
    let tab = cx.new(|cx| DiscordTab::new(tab_player, is_snap, cx));
    let view = tab.clone();
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(view, window, cx));
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(900.), gpui_kit::px(1400.)));
    draw(cx);
    (Fixture { tab, player, sink }, cx)
}

fn is_shown(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.debug_bounds(selector).is_some()
}

fn read_stored(cx: &mut VisualTestContext) -> tidal_client::settings::Settings {
    cx.update(|_, cx| AppState::global(cx).settings_file.load().unwrap())
}

fn read_input(fixture: &Fixture, cx: &mut VisualTestContext) -> String {
    fixture.tab.read_with(cx, |tab, cx| {
        tab.input.as_ref().unwrap().read(cx).value().to_string()
    })
}

fn advance_save_delay(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_millis(600));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn the_switch_turns_the_presence_on_and_reveals_the_status_text(cx: &mut TestAppContext) {
    let (fixture, cx) = open_tab(cx, false, false);
    assert!(!is_shown(cx, "discord-status-text"));

    click(cx, "discord-rpc-switch");

    wait_until(cx, |_| {
        fixture
            .sink
            .labels
            .borrow()
            .contains(&"discord true".to_string())
    });
    assert!(read_stored(cx).discord_rpc);
    draw(cx);
    assert!(is_shown(cx, "discord-status-text"));
    assert!(is_shown(cx, "discord-server-row"));
    assert!(is_shown(cx, "discord-profile-card"));

    click(cx, "discord-rpc-switch");
    wait_until(cx, |cx| {
        draw(cx);
        !is_shown(cx, "discord-status-text")
    });
}

#[gpui_kit::test]
fn typed_status_text_is_saved_after_a_pause(cx: &mut TestAppContext) {
    let (fixture, cx) = open_tab(cx, false, true);
    click(cx, "discord-status-text");
    cx.simulate_input("Now: {track}");

    assert_eq!(read_stored(cx).discord_status_text, "");
    advance_save_delay(cx);

    wait_until(cx, |_| {
        fixture
            .sink
            .labels
            .borrow()
            .contains(&"discord text Now: {track}".to_string())
    });
    assert_eq!(read_stored(cx).discord_status_text, "Now: {track}");
}

#[gpui_kit::test]
fn switching_the_presence_off_keeps_text_typed_just_before(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_tab(cx, false, true);
    click(cx, "discord-status-text");
    cx.simulate_input("Quick");

    click(cx, "discord-rpc-switch");

    wait_until(cx, |cx| read_stored(cx).discord_status_text == "Quick");
}

#[gpui_kit::test]
fn leaving_the_tab_keeps_text_typed_just_before(cx: &mut TestAppContext) {
    let (player, _sink) = start_services(cx, true);
    let sheet = cx.new(|cx| SettingsSheet::new(TabId::Discord, player, cx));
    let view = sheet.clone();
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(view, window, cx));
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(1400.)));
    draw(cx);
    click(cx, "discord-status-text");
    cx.simulate_input("Quick");

    sheet.update(cx, |sheet, cx| sheet.select(TabId::General, cx));

    wait_until(cx, |cx| read_stored(cx).discord_status_text == "Quick");
}

#[gpui_kit::test]
fn a_tag_button_inserts_its_tag_at_the_caret_and_saves(cx: &mut TestAppContext) {
    let (fixture, cx) = open_tab(cx, false, true);
    click(cx, "discord-status-text");
    cx.simulate_input("By ");

    click(cx, "discord-tag-artist");
    cx.simulate_input("!");

    assert_eq!(read_input(&fixture, cx), "By {artist}!");
    advance_save_delay(cx);
    wait_until(cx, |cx| {
        read_stored(cx).discord_status_text == "By {artist}!"
    });
}

#[gpui_kit::test]
fn the_snap_notice_shows_only_under_snap(cx: &mut TestAppContext) {
    let (_, cx) = open_tab(cx, false, false);
    assert!(!is_shown(cx, "snap-notice"));
}

#[gpui_kit::test]
fn the_snap_notice_copies_the_relay_and_says_so_briefly(cx: &mut TestAppContext) {
    let (fixture, cx) = open_tab(cx, true, false);
    assert!(is_shown(cx, "snap-notice"));

    click(cx, "snap-copy");

    assert_eq!(
        cx.read_from_clipboard().and_then(|item| item.text()),
        Some(SNAP_RELAY.to_string())
    );
    assert!(fixture.tab.read_with(cx, |tab, _| tab.is_copied));
    cx.executor().advance_clock(Duration::from_millis(1600));
    cx.run_until_parked();
    assert!(!fixture.tab.read_with(cx, |tab, _| tab.is_copied));
}

#[gpui_kit::test]
fn the_sample_fills_the_tags_and_falls_back_to_the_app_name(cx: &mut TestAppContext) {
    let (fixture, cx) = open_tab(cx, false, false);

    let showcase = fixture
        .player
        .read_with(cx, |player, _| Sample::from_player(player));
    assert_eq!(
        showcase.fill("{track} by {artist} on {album}"),
        "High Hopes by Pink Floyd on The Division Bell"
    );
    assert_eq!(showcase.fill("  "), "TIDAL via SONE");
    assert_eq!(showcase.quality, "24-BIT 192KHZ FLAC");

    fixture.player.update(cx, |player, cx| {
        player.play_queue(make_tracks(&[7]), 0, make_source(), cx)
    });
    let live = fixture
        .player
        .read_with(cx, |player, _| Sample::from_player(player));
    assert_eq!(live.fill(" {album} / {track} "), "Album 7 / Song 7");
    assert_eq!(live.fill("{ {x} {artist}}"), "{ {x} Artist 7}");
    assert_eq!(live.artist, "Artist 7");
    assert!(live.cover_url.is_some());
}
