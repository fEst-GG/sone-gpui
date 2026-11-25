use fake_tidal::FakeTidal;
use gpui_kit::base::Root;
use gpui_kit::{AppContext, Entity, TestAppContext, VisualTestContext};
use serde_json::json;
use tokio::sync::mpsc::unbounded_channel;

use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::backend::AppState;
use crate::collection::test_support::{connect_library, wait_until};
use crate::playback::Player;
use crate::reports::test_support::RecordingSink;
use crate::reports::{PlayReports, ReportCommand, ReportSink, ScrobblerOverview, ScrobblerStatus};
use crate::settings::scrobble_tests::{make_endpoints, serve};
use crate::settings::AppSettings;
use crate::settings_sheet::tests::{click, draw};
use crate::settings_sheet::{SettingsSheet, TabId};

struct Fixture {
    sheet: Entity<SettingsSheet>,
    settings: Entity<AppSettings>,
    server: FakeTidal,
    sink: RecordingSink,
}

struct NullSink;

impl ReportSink for NullSink {
    fn send(&self, _: ReportCommand) {}
}

fn open_tab(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    open_tab_with(cx, |sink| Box::new(sink.clone()))
}

fn open_tab_with(
    cx: &mut TestAppContext,
    make_sink: impl FnOnce(&RecordingSink) -> Box<dyn ReportSink>,
) -> (Fixture, &mut VisualTestContext) {
    let server = connect_library(cx, |_| {});
    cx.update(|cx| apply_theme(DEFAULT_THEME, cx));
    let (_, events) = unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    cx.update(|cx| AppSettings::init(player.clone(), cx));
    let settings = cx.update(|cx| AppSettings::global(cx));
    let endpoints = make_endpoints(&server);
    settings.update(cx, |settings, _| settings.use_test_endpoints(endpoints));
    let sink = RecordingSink::default();
    let (_, notices) = unbounded_channel();
    let boxed = make_sink(&sink);
    let reporting_player = player.clone();
    cx.update(|cx| {
        let reports = PlayReports::with_sink(boxed, notices, reporting_player, cx);
        PlayReports::activate(reports, cx);
    });
    let sheet = cx.new(|cx| SettingsSheet::new(TabId::Scrobble, player, cx));
    let view = sheet.clone();
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(view, window, cx));
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(1000.)));
    draw(cx);
    (
        Fixture {
            sheet,
            settings,
            server,
            sink,
        },
        cx,
    )
}

fn make_status(name: &str, is_connected: bool, username: Option<&str>) -> ScrobblerStatus {
    ScrobblerStatus {
        name: name.into(),
        is_connected,
        username: username.map(Into::into),
    }
}

fn set_overview(fixture: &Fixture, statuses: Vec<ScrobblerStatus>, queue_size: usize) {
    *fixture.sink.overview.borrow_mut() = ScrobblerOverview {
        statuses,
        queue_size,
    };
}

fn is_shown(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.debug_bounds(selector).is_some()
}

fn wait_for_shown(cx: &mut VisualTestContext, selector: &'static str) {
    wait_until(cx, |cx| {
        draw(cx);
        is_shown(cx, selector)
    });
}

fn is_gone(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    draw(cx);
    !is_shown(cx, selector)
}

fn read_stored(cx: &mut VisualTestContext) -> tidal_client::settings::Settings {
    cx.update(|_, cx| AppState::global(cx).settings_file.load().unwrap())
}

#[gpui_kit::test]
fn the_providers_show_even_when_the_reporter_never_answers(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_tab_with(cx, |_| Box::new(NullSink));

    wait_for_shown(cx, "connect-lastfm");
    assert!(is_shown(cx, "connect-librefm"));
    assert!(is_shown(cx, "connect-listenbrainz"));
}

#[gpui_kit::test]
fn a_connected_provider_offers_to_disconnect_instead_of_connecting(cx: &mut TestAppContext) {
    let (fixture, cx) = open_tab(cx);
    wait_for_shown(cx, "connect-lastfm");
    set_overview(
        &fixture,
        vec![make_status("lastfm", true, Some("listener"))],
        0,
    );
    fixture
        .settings
        .update(cx, |settings, cx| settings.refresh_scrobblers(cx));

    wait_for_shown(cx, "disconnect-lastfm");
    assert!(!is_shown(cx, "connect-lastfm"));
    assert!(is_shown(cx, "connect-librefm"));

    click(cx, "disconnect-lastfm");
    wait_until(cx, |_| {
        fixture
            .sink
            .labels
            .borrow()
            .contains(&"remove scrobbler lastfm".to_string())
    });
}

#[gpui_kit::test]
fn last_fm_connects_through_the_browser_and_the_authorize_button(cx: &mut TestAppContext) {
    let (fixture, cx) = open_tab(cx);
    wait_for_shown(cx, "connect-lastfm");
    serve(
        &fixture.server,
        "GET",
        "/audioscrobbler/",
        json!({ "token": "t" }),
    );

    click(cx, "connect-lastfm");
    wait_for_shown(cx, "authorize-lastfm");
    assert!(!is_shown(cx, "connect-lastfm"));
    assert_eq!(
        cx.opened_url(),
        Some(fixture.server.url("/browser/?api_key=key&token=t"))
    );

    serve(
        &fixture.server,
        "POST",
        "/audioscrobbler/",
        json!({ "session": { "name": "listener", "key": "session-key" } }),
    );
    click(cx, "authorize-lastfm");
    wait_until(cx, |_| {
        fixture
            .sink
            .labels
            .borrow()
            .contains(&"add scrobbler lastfm".to_string())
    });
    assert_eq!(
        read_stored(cx).scrobble.lastfm.unwrap().username,
        "listener"
    );
}

#[gpui_kit::test]
fn reopening_the_tab_forgets_an_unfinished_authorization(cx: &mut TestAppContext) {
    let (fixture, cx) = open_tab(cx);
    wait_for_shown(cx, "connect-lastfm");
    serve(
        &fixture.server,
        "GET",
        "/audioscrobbler/",
        json!({ "token": "t" }),
    );
    click(cx, "connect-lastfm");
    wait_for_shown(cx, "authorize-lastfm");

    fixture.sheet.update(cx, |sheet, cx| {
        sheet.select(TabId::General, cx);
        sheet.select(TabId::Scrobble, cx);
    });

    wait_for_shown(cx, "connect-lastfm");
    assert!(is_gone(cx, "authorize-lastfm"));
}

#[gpui_kit::test]
fn a_failed_authorization_keeps_the_button_and_shows_the_error(cx: &mut TestAppContext) {
    let (fixture, cx) = open_tab(cx);
    wait_for_shown(cx, "connect-librefm");
    serve(
        &fixture.server,
        "GET",
        "/audioscrobbler/",
        json!({ "token": "t" }),
    );
    click(cx, "connect-librefm");
    wait_for_shown(cx, "authorize-librefm");

    serve(
        &fixture.server,
        "POST",
        "/audioscrobbler/",
        json!({ "error": 14, "message": "Unauthorized Token" }),
    );
    click(cx, "authorize-librefm");

    wait_for_shown(cx, "scrobble-error");
    assert!(is_shown(cx, "authorize-librefm"));
}

#[gpui_kit::test]
fn listenbrainz_connects_once_a_token_is_typed(cx: &mut TestAppContext) {
    let (fixture, cx) = open_tab(cx);
    wait_for_shown(cx, "connect-listenbrainz");
    click(cx, "connect-listenbrainz");
    assert!(fixture
        .sink
        .labels
        .borrow()
        .iter()
        .all(|label| !label.starts_with("add")));

    click(cx, "listenbrainz-token");
    cx.simulate_input("user-token");
    draw(cx);
    serve(
        &fixture.server,
        "GET",
        "/auth/listenbrainz",
        json!({ "valid": true, "user_name": "listener" }),
    );
    set_overview(
        &fixture,
        vec![make_status("listenbrainz", true, Some("listener"))],
        0,
    );
    click(cx, "connect-listenbrainz");

    wait_until(cx, |_| {
        fixture
            .sink
            .labels
            .borrow()
            .contains(&"add scrobbler listenbrainz".to_string())
    });
    wait_until(cx, |cx| is_gone(cx, "listenbrainz-token"));
    assert!(is_shown(cx, "disconnect-listenbrainz"));
}

#[gpui_kit::test]
fn the_report_plays_switch_saves_and_tells_the_reporter(cx: &mut TestAppContext) {
    let (fixture, cx) = open_tab(cx);
    assert!(read_stored(cx).report_plays);

    click(cx, "report-plays-switch");

    wait_until(cx, |_| {
        fixture
            .sink
            .labels
            .borrow()
            .contains(&"reporting false".to_string())
    });
    assert!(!read_stored(cx).report_plays);
    assert!(!fixture
        .settings
        .read_with(cx, |settings, _| settings.get().report_plays));
}

#[gpui_kit::test]
fn the_pending_scrobbles_show_only_when_the_queue_is_not_empty(cx: &mut TestAppContext) {
    let (fixture, cx) = open_tab(cx);
    wait_for_shown(cx, "connect-lastfm");
    assert!(!is_shown(cx, "scrobble-queue"));

    set_overview(&fixture, Vec::new(), 3);
    fixture
        .settings
        .update(cx, |settings, cx| settings.refresh_scrobblers(cx));

    wait_for_shown(cx, "scrobble-queue");
}
