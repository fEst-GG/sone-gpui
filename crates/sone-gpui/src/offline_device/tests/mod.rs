use fake_tidal::{FakeState, FakeTidal, Fault, OFFLINE_DEVICE_LIMIT};
use gpui_kit::base::Root;
use gpui_kit::{
    div, px, size, AppContext, Context, Entity, IntoElement, Modifiers, ParentElement, Render,
    Styled, Subscription, TestAppContext, VisualTestContext, Window,
};
use sone_core::SoneError;
use sone_store::OfflineCollection;

use super::{describe_refusal, DeviceList, DevicePrompt, DeviceSection, OfflineDevice};
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::backend::AppState;
use crate::collection::test_support::{connect_library, wait_until};
use crate::offline::Downloads;
use crate::settings_sheet::{SettingsHost, TabId};

mod devices;
mod refusal;
mod switch;
mod triggers;

const OFFLINE_CLIENTS_PATH: &str = "/v1/users/1/clients/offline";

struct DeviceHost {
    device: Entity<OfflineDevice>,
    _subscription: Subscription,
}

impl Render for DeviceHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .size_full()
            .child(DeviceSection::new(self.device.clone()))
            .child(self.device.clone())
    }
}

struct Fixture {
    server: FakeTidal,
    device: Entity<OfflineDevice>,
}

fn open_device(
    cx: &mut TestAppContext,
    (is_enabled, is_blocked): (bool, bool),
    prepare: impl FnOnce(&mut FakeState),
) -> (Fixture, &mut VisualTestContext) {
    let server = connect_library(cx, |_| {});
    prepare(&mut server.state());
    let device = cx.update(|cx| {
        apply_theme(DEFAULT_THEME, cx);
        OfflineDevice::init(is_enabled, is_blocked, cx);
        OfflineDevice::try_global(cx).unwrap()
    });
    let host_device = device.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let host = cx.new(|cx| DeviceHost {
            _subscription: cx.observe(&host_device, |_, _, cx| cx.notify()),
            device: host_device,
        });
        Root::new(host, window, cx)
    });
    cx.simulate_resize(size(px(900.), px(900.)));
    draw(cx);
    (Fixture { server, device }, cx)
}

fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn is_shown(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    draw(cx);
    cx.debug_bounds(selector).is_some()
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    draw(cx);
    let position = cx.debug_bounds(selector).unwrap().center();
    cx.simulate_click(position, Modifiers::default());
    draw(cx);
}

fn read_session(cx: &mut VisualTestContext) {
    let client = cx.update(|_, cx| AppState::global(cx).tidal_client.clone());
    let runtime = cx.update(|_, cx| AppState::global(cx).runtime_handle());
    runtime.block_on(client.get_session_info()).unwrap();
}

fn set_loved_tracks_download(cx: &mut VisualTestContext, is_enabled: bool) {
    let edit = cx.update(|_, cx| {
        Downloads::global(cx).update(cx, |downloads, cx| {
            downloads.set_enabled(OfflineCollection::LovedTracks, is_enabled, cx)
        })
    });
    cx.update(|_, cx| cx.spawn(async move |_| edit.await).detach());
    cx.run_until_parked();
}

fn is_registering(fixture: &Fixture, cx: &mut VisualTestContext) -> bool {
    fixture
        .device
        .read_with(cx, |device, _| device.is_registering())
}

fn is_authorized(fixture: &Fixture) -> bool {
    let state = fixture.server.state();
    state.session_client().unwrap().is_authorized_for_offline
}

fn read_prompt(fixture: &Fixture, cx: &mut VisualTestContext) -> Option<DevicePrompt> {
    fixture
        .device
        .read_with(cx, |device, _| device.prompt.clone())
}

#[gpui_kit::test]
fn registration_waits_for_the_first_download_and_happens_once(cx: &mut TestAppContext) {
    let (fixture, cx) = open_device(cx, (true, false), |_| {});
    let session_check = cx.update(|_, cx| crate::auth::check_session(cx));
    cx.update(|_, cx| cx.spawn(async move |_| session_check.await).detach());
    wait_until(cx, |cx| {
        cx.update(|_, cx| AppState::global(cx).tidal_client.session_device().is_some())
    });
    assert!(fixture
        .server
        .requests_to("POST", OFFLINE_CLIENTS_PATH)
        .is_empty());

    set_loved_tracks_download(cx, true);
    wait_until(cx, |cx| !is_registering(&fixture, cx));
    set_loved_tracks_download(cx, false);
    set_loved_tracks_download(cx, true);

    let post_requests = fixture.server.requests_to("POST", OFFLINE_CLIENTS_PATH);
    assert_eq!(post_requests.len(), 1);
    assert_eq!(post_requests[0].form("clientId"), "501");
    assert!(post_requests[0].form("name").starts_with("SONE"));
    assert!(is_authorized(&fixture));
    assert_eq!(read_prompt(&fixture, cx), None);
}

#[gpui_kit::test]
fn an_authorized_computer_is_not_registered_again(cx: &mut TestAppContext) {
    let (fixture, cx) = open_device(cx, (true, false), |state| {
        state.clients[0].is_authorized_for_offline = true
    });

    set_loved_tracks_download(cx, true);
    wait_until(cx, |cx| !is_registering(&fixture, cx));

    assert_eq!(fixture.server.requests_to("GET", "/v1/sessions").len(), 1);
    assert!(fixture
        .server
        .requests_to("POST", OFFLINE_CLIENTS_PATH)
        .is_empty());
}

#[gpui_kit::test]
fn the_device_limit_opens_the_prompt_and_the_download_stays_on(cx: &mut TestAppContext) {
    let (fixture, cx) = open_device(cx, (true, false), |state| {
        for id in 0..OFFLINE_DEVICE_LIMIT as u64 {
            state.add_authorized_client(id + 1, "Phone");
        }
    });

    set_loved_tracks_download(cx, true);
    wait_until(cx, |cx| read_prompt(&fixture, cx).is_some());
    set_loved_tracks_download(cx, false);
    set_loved_tracks_download(cx, true);

    assert_eq!(read_prompt(&fixture, cx), Some(DevicePrompt::DeviceLimit));
    draw(cx);
    assert_eq!(
        cx.debug_bounds("offline-limit").map(|bounds| bounds.size),
        Some(size(px(900.), px(900.)))
    );
    assert_eq!(
        fixture
            .server
            .requests_to("POST", OFFLINE_CLIENTS_PATH)
            .len(),
        1
    );
    let is_downloading = cx.update(|_, cx| {
        Downloads::global(cx)
            .read(cx)
            .is_enabled(&OfflineCollection::LovedTracks)
    });
    assert!(is_downloading);

    click(cx, "confirm-prompt-confirm");
    wait_until(cx, |cx| {
        let device_list = fixture
            .device
            .read_with(cx, |device, _| device.device_list().cloned());
        matches!(device_list, Some(DeviceList::Ready(devices)) if devices.len() == OFFLINE_DEVICE_LIMIT)
    });
    assert!(!is_shown(cx, "offline-limit"));
    let open_tab = cx.update(|_, cx| SettingsHost::global(cx).read(cx).open_tab());
    assert_eq!(open_tab, Some(TabId::General));
}

#[gpui_kit::test]
fn a_lost_connection_retries_on_the_next_download(cx: &mut TestAppContext) {
    let (fixture, cx) = open_device(cx, (true, false), |_| {});
    fixture
        .server
        .fail_next("POST", OFFLINE_CLIENTS_PATH, Fault::DropBeforeApply);

    set_loved_tracks_download(cx, true);
    wait_until(cx, |cx| !is_registering(&fixture, cx));
    assert!(!is_authorized(&fixture));
    set_loved_tracks_download(cx, false);
    set_loved_tracks_download(cx, true);
    wait_until(cx, |cx| !is_registering(&fixture, cx));

    assert_eq!(
        fixture
            .server
            .requests_to("POST", OFFLINE_CLIENTS_PATH)
            .len(),
        2
    );
    assert!(is_authorized(&fixture));
    assert_eq!(read_prompt(&fixture, cx), None);
}

fn assert_registration_waits(
    policy: (bool, bool),
    posts_after_switch: usize,
    cx: &mut TestAppContext,
) {
    let (fixture, cx) = open_device(cx, policy, |_| {});

    set_loved_tracks_download(cx, true);
    assert!(fixture
        .server
        .requests_to("POST", OFFLINE_CLIENTS_PATH)
        .is_empty());
    click(cx, "offline-device-switch");
    wait_until(cx, |cx| !is_registering(&fixture, cx));

    let post_requests = fixture.server.requests_to("POST", OFFLINE_CLIENTS_PATH);
    assert_eq!(post_requests.len(), posts_after_switch);
}

#[gpui_kit::test]
fn registration_turned_off_in_the_settings_waits_for_the_switch(cx: &mut TestAppContext) {
    assert_registration_waits((false, false), 1, cx);
}

#[gpui_kit::test]
fn registration_blocked_by_the_environment_never_happens(cx: &mut TestAppContext) {
    assert_registration_waits((true, true), 0, cx);
}

#[test]
fn a_refusal_names_the_sub_status_and_the_user_message() {
    let refusals = [
        r#"{"status":403,"subStatus":1007,"userMessage":"Too many devices"}"#,
        "<html>Forbidden</html>",
    ]
    .map(|body| {
        describe_refusal(&SoneError::Api {
            status: 403,
            body: body.into(),
        })
    });

    assert_eq!(
        refusals,
        [
            r#"API error (status 403, subStatus 1007, userMessage "Too many devices")"#,
            "API error (status 403, subStatus null, userMessage null)",
        ]
    );
}
