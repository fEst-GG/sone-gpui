use fake_tidal::OFFLINE_DEVICE_LIMIT;
use gpui_kit::TestAppContext;
use sone_core::SoneError;
use tidal_client::tidal_api::TidalDevice;

use super::{
    click, is_authorized, is_shown, open_device, read_prompt, read_session,
    set_loved_tracks_download,
};
use crate::backend::AppState;
use crate::collection::test_support::wait_until;
use crate::offline_device::{DeviceList, OfflineDevice};

#[gpui_kit::test]
fn deauthorizing_a_device_asks_first_and_marks_this_computer(cx: &mut TestAppContext) {
    let (fixture, cx) = open_device(cx, (true, false), |state| {
        state.clients[0].is_authorized_for_offline = true;
        state.add_authorized_client(7, "Phone");
    });

    click(cx, "offline-devices-manage");
    wait_until(cx, |cx| is_shown(cx, "offline-device-row-7"));
    assert!(is_shown(cx, "offline-device-this"));
    click(cx, "offline-device-deauthorize-7");
    assert!(is_shown(cx, "offline-deauthorize"));
    click(cx, "confirm-prompt-cancel");
    cx.run_until_parked();
    assert!(!is_shown(cx, "offline-deauthorize"));
    assert!(fixture
        .server
        .requests_to("DELETE", "/clients/offline")
        .is_empty());

    click(cx, "offline-device-deauthorize-7");
    click(cx, "confirm-prompt-confirm");
    wait_until(cx, |cx| !is_shown(cx, "offline-device-row-7"));

    let delete_requests = fixture.server.requests_to("DELETE", "/clients/offline");
    assert_eq!(delete_requests.len(), 1);
    assert_eq!(delete_requests[0].path, "/v1/users/1/clients/offline/7");
    assert!(is_shown(cx, "offline-device-row-501"));
    assert!(is_authorized(&fixture));
}

#[gpui_kit::test]
fn signing_out_deauthorizes_this_computer_before_dropping_the_tokens(cx: &mut TestAppContext) {
    let (fixture, cx) = open_device(cx, (true, false), |state| {
        state.clients[0].is_authorized_for_offline = true
    });
    read_session(cx);

    let sign_out_task = cx.update(|_, cx| crate::auth::sign_out(cx));
    cx.update(|_, cx| cx.spawn(async move |_| sign_out_task.await).detach());
    wait_until(cx, |cx| {
        cx.update(|_, cx| AppState::global(cx).tidal_client.tokens().is_none())
    });

    let delete_requests = fixture.server.requests_to("DELETE", "/clients/offline/501");
    assert_eq!(delete_requests.len(), 1);
    assert_eq!(
        delete_requests[0].header("authorization"),
        Some("Bearer token-0")
    );
    assert!(!is_authorized(&fixture));
}

#[gpui_kit::test]
fn a_refusal_is_forgotten_when_the_account_signs_out(cx: &mut TestAppContext) {
    let (fixture, cx) = open_device(cx, (true, false), |state| {
        for id in 0..OFFLINE_DEVICE_LIMIT as u64 {
            state.add_authorized_client(id + 1, "Phone");
        }
    });
    set_loved_tracks_download(cx, true);
    wait_until(cx, |cx| read_prompt(&fixture, cx).is_some());

    let sign_out_task = cx.update(|_, cx| crate::auth::sign_out(cx));
    cx.update(|_, cx| cx.spawn(async move |_| sign_out_task.await).detach());
    wait_until(cx, |cx| {
        cx.update(|_, cx| AppState::global(cx).tidal_client.tokens().is_none())
    });

    let (is_refused, prompt) = fixture
        .device
        .read_with(cx, |device, _| (device.is_refused(), device.prompt.clone()));
    assert!(!is_refused);
    assert_eq!(prompt, None);
    assert!(!is_shown(cx, "offline-limit"));
}

#[gpui_kit::test]
fn a_registration_answered_after_sign_out_changes_nothing(cx: &mut TestAppContext) {
    let (fixture, cx) = open_device(cx, (true, false), |_| {});
    let refusal = SoneError::Api {
        status: 400,
        body: String::new(),
    };

    let session_generation = fixture.device.update(cx, |device, _| {
        device.is_registering = true;
        device.session_generation
    });
    cx.update(|_, cx| OfflineDevice::reset_session(cx));
    fixture.device.update(cx, |device, cx| {
        device.finish_registration(Err(refusal), session_generation, cx)
    });

    let (is_refused, prompt) = fixture
        .device
        .read_with(cx, |device, _| (device.is_refused(), device.prompt.clone()));
    assert!(!is_refused);
    assert_eq!(prompt, None);
}

#[gpui_kit::test]
fn an_older_device_list_answer_does_not_replace_a_newer_one(cx: &mut TestAppContext) {
    let (fixture, cx) = open_device(cx, (true, false), |_| {});
    let phone = TidalDevice {
        id: 7,
        name: "Phone".into(),
        is_authorized_for_offline: true,
        authorized_for_offline_date: None,
    };

    fixture.device.update(cx, |device, cx| {
        device.device_list = Some(DeviceList::Pending);
        device.list_generation = 2;
        device.finish_device_list(Ok(Vec::new()), 2, cx);
        device.finish_device_list(Ok(vec![phone]), 1, cx);
    });

    let device_list = fixture
        .device
        .read_with(cx, |device, _| device.device_list().cloned());
    assert_eq!(device_list, Some(DeviceList::Ready(Vec::new())));
}

#[gpui_kit::test]
fn signing_out_during_a_registration_waits_for_it_and_deauthorizes(cx: &mut TestAppContext) {
    let (fixture, cx) = open_device(cx, (true, false), |_| {});
    let held_reply = fixture.server.hold_next("POST", "/clients/offline");
    set_loved_tracks_download(cx, true);
    wait_until(cx, |_| fixture.server.held_count() == 0);

    let sign_out_task = cx.update(|_, cx| crate::auth::sign_out(cx));
    cx.update(|_, cx| cx.spawn(async move |_| sign_out_task.await).detach());
    held_reply.release();
    wait_until(cx, |cx| {
        cx.update(|_, cx| AppState::global(cx).tidal_client.tokens().is_none())
    });

    let delete_requests = fixture.server.requests_to("DELETE", "/clients/offline");
    assert_eq!(delete_requests.len(), 1);
    assert_eq!(delete_requests[0].path, "/v1/users/1/clients/offline/501");
    assert!(!is_authorized(&fixture));
}

#[gpui_kit::test]
fn signing_out_with_registration_blocked_sends_nothing_about_the_device(cx: &mut TestAppContext) {
    let (fixture, cx) = open_device(cx, (true, true), |state| {
        state.clients[0].is_authorized_for_offline = true
    });
    read_session(cx);

    let sign_out_task = cx.update(|_, cx| crate::auth::sign_out(cx));
    cx.update(|_, cx| cx.spawn(async move |_| sign_out_task.await).detach());
    wait_until(cx, |cx| {
        cx.update(|_, cx| AppState::global(cx).tidal_client.tokens().is_none())
    });

    assert_eq!(fixture.server.requests_to("GET", "/v1/sessions").len(), 1);
    assert!(fixture
        .server
        .requests_to("DELETE", "/clients/offline")
        .is_empty());
}

#[gpui_kit::test]
fn a_refusal_after_the_switch_went_off_opens_no_prompt(cx: &mut TestAppContext) {
    let (fixture, cx) = open_device(cx, (true, false), |_| {});
    let refusal = SoneError::Api {
        status: 400,
        body: String::new(),
    };

    fixture.device.update(cx, |device, cx| {
        device.is_enabled = false;
        let session_generation = device.session_generation;
        device.finish_registration(Err(refusal), session_generation, cx);
    });

    assert_eq!(read_prompt(&fixture, cx), None);
}

#[gpui_kit::test]
fn an_open_device_list_shows_this_computer_once_it_is_registered(cx: &mut TestAppContext) {
    let (fixture, cx) = open_device(cx, (true, false), |_| {});
    click(cx, "offline-devices-manage");
    wait_until(cx, |cx| is_shown(cx, "offline-devices-empty"));

    set_loved_tracks_download(cx, true);
    wait_until(cx, |cx| is_shown(cx, "offline-device-row-501"));

    assert!(is_shown(cx, "offline-device-this"));
    assert!(is_authorized(&fixture));
}
