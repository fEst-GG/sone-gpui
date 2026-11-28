use fake_tidal::Fault;
use gpui_kit::TestAppContext;
use sone_core::SoneError;

use super::{
    click, is_authorized, is_registering, is_shown, open_device, read_prompt, read_session,
    set_loved_tracks_download, OFFLINE_CLIENTS_PATH,
};
use crate::backend::AppState;
use crate::collection::test_support::wait_until;
use crate::offline::Downloads;
use crate::offline_device::DevicePrompt;
use crate::toast::Toaster;

#[gpui_kit::test]
fn turning_the_computer_off_deauthorizes_it_and_asks_about_the_downloads(cx: &mut TestAppContext) {
    let (fixture, cx) = open_device(cx, (true, false), |state| {
        state.clients[0].is_authorized_for_offline = true
    });
    read_session(cx);
    set_loved_tracks_download(cx, true);
    wait_until(cx, |cx| {
        cx.update(|_, cx| !Downloads::global(cx).read(cx).is_empty())
    });

    click(cx, "offline-device-switch");
    wait_until(cx, |cx| read_prompt(&fixture, cx).is_some());

    assert_eq!(
        read_prompt(&fixture, cx),
        Some(DevicePrompt::DownloadRemoval)
    );
    let delete_requests = fixture.server.requests_to("DELETE", "/clients/offline");
    assert_eq!(delete_requests[0].path, "/v1/users/1/clients/offline/501");
    assert!(!is_authorized(&fixture));
    wait_until(cx, |cx| {
        let stored_settings = cx.update(|_, cx| AppState::global(cx).settings_file.load().unwrap());
        !stored_settings.offline_device_registration
    });

    click(cx, "confirm-prompt-confirm");
    wait_until(cx, |cx| {
        cx.update(|_, cx| Downloads::global(cx).read(cx).is_empty())
    });
    assert_eq!(read_prompt(&fixture, cx), None);
}

#[gpui_kit::test]
fn a_failed_deauthorization_shows_an_error_instead_of_the_downloads_question(
    cx: &mut TestAppContext,
) {
    let (fixture, cx) = open_device(cx, (true, false), |state| {
        state.clients[0].is_authorized_for_offline = true
    });
    read_session(cx);
    set_loved_tracks_download(cx, true);
    fixture.server.fail_next(
        "DELETE",
        "/clients/offline",
        Fault::Status(503, String::new()),
    );

    click(cx, "offline-device-switch");
    wait_until(cx, |cx| {
        cx.update(|_, cx| Toaster::global(cx).read(cx).latest_error().is_some())
    });

    assert_eq!(read_prompt(&fixture, cx), None);
    assert!(is_authorized(&fixture));
    let is_enabled = fixture
        .device
        .read_with(cx, |device, _| device.is_enabled());
    assert!(is_enabled);
}

#[gpui_kit::test]
fn turning_the_switch_off_waits_for_a_running_registration(cx: &mut TestAppContext) {
    let (fixture, cx) = open_device(cx, (true, false), |_| {});
    let held_reply = fixture.server.hold_next("POST", "/clients/offline");
    set_loved_tracks_download(cx, true);
    wait_until(cx, |_| fixture.server.held_count() == 0);

    click(cx, "offline-device-switch");
    held_reply.release();
    wait_until(cx, |cx| read_prompt(&fixture, cx).is_some());

    let delete_requests = fixture.server.requests_to("DELETE", "/clients/offline");
    assert_eq!(delete_requests.len(), 1);
    assert!(!is_authorized(&fixture));
    assert_eq!(
        read_prompt(&fixture, cx),
        Some(DevicePrompt::DownloadRemoval)
    );
}

#[gpui_kit::test]
fn turning_the_switch_back_on_before_the_removal_lands_registers_again(cx: &mut TestAppContext) {
    let (fixture, cx) = open_device(cx, (true, false), |state| {
        state.clients[0].is_authorized_for_offline = true
    });
    read_session(cx);
    set_loved_tracks_download(cx, true);
    let held_reply = fixture.server.hold_next("DELETE", "/clients/offline");

    click(cx, "offline-device-switch");
    wait_until(cx, |_| fixture.server.held_count() == 0);
    click(cx, "offline-device-switch");
    held_reply.release();
    wait_until(cx, |_| {
        !fixture
            .server
            .requests_to("POST", OFFLINE_CLIENTS_PATH)
            .is_empty()
    });
    wait_until(cx, |cx| !is_registering(&fixture, cx));

    assert!(is_authorized(&fixture));
    assert_eq!(read_prompt(&fixture, cx), None);
}

#[gpui_kit::test]
fn a_failed_removal_from_the_list_keeps_a_switch_that_was_off(cx: &mut TestAppContext) {
    let (fixture, cx) = open_device(cx, (false, false), |state| {
        state.clients[0].is_authorized_for_offline = true
    });
    fixture.server.fail_next(
        "DELETE",
        "/clients/offline",
        Fault::Status(503, String::new()),
    );

    click(cx, "offline-devices-manage");
    wait_until(cx, |cx| is_shown(cx, "offline-device-row-501"));
    click(cx, "offline-device-deauthorize-501");
    click(cx, "confirm-prompt-confirm");
    wait_until(cx, |cx| {
        cx.update(|_, cx| Toaster::global(cx).read(cx).latest_error().is_some())
    });

    let is_enabled = fixture.device.read_with(cx, |device, _| device.is_enabled);
    assert!(!is_enabled);
}

#[gpui_kit::test]
fn removing_this_computer_while_blocked_keeps_the_stored_switch(cx: &mut TestAppContext) {
    let (fixture, cx) = open_device(cx, (true, true), |state| {
        state.clients[0].is_authorized_for_offline = true
    });

    click(cx, "offline-devices-manage");
    wait_until(cx, |cx| is_shown(cx, "offline-device-row-501"));
    click(cx, "offline-device-deauthorize-501");
    click(cx, "confirm-prompt-confirm");
    wait_until(cx, |_| !is_authorized(&fixture));
    cx.run_until_parked();

    let stored_settings = cx.update(|_, cx| AppState::global(cx).settings_file.load().unwrap());
    assert!(stored_settings.offline_device_registration);
    let is_enabled = fixture.device.read_with(cx, |device, _| device.is_enabled);
    assert!(is_enabled);
}

#[gpui_kit::test]
fn a_refusal_keeps_an_open_prompt(cx: &mut TestAppContext) {
    let (fixture, cx) = open_device(cx, (true, false), |_| {});
    let refusal = SoneError::Api {
        status: 400,
        body: String::new(),
    };

    fixture.device.update(cx, |device, cx| {
        device.prompt = Some(DevicePrompt::DownloadRemoval);
        let session_generation = device.session_generation;
        device.finish_registration(Err(refusal), session_generation, cx);
    });

    assert_eq!(
        read_prompt(&fixture, cx),
        Some(DevicePrompt::DownloadRemoval)
    );
    let is_refused = fixture
        .device
        .read_with(cx, |device, _| device.is_refused());
    assert!(is_refused);
}
