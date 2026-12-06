use fake_tidal::{Fault, OFFLINE_DEVICE_LIMIT};
use gpui_kit::TestAppContext;

use super::{
    is_registering, open_device, read_prompt, set_loved_tracks_download, Fixture,
    OFFLINE_CLIENTS_PATH,
};
use crate::collection::test_support::wait_until;
use crate::offline_device::{DevicePrompt, Refusal};

const CLIENTS_PATH: &str = "/v1/users/1/clients";
const FORBIDDEN: &str = r#"{"status":403,"subStatus":6002,"userMessage":"Forbidden"}"#;

fn refuse_registration(fixture: &Fixture) {
    fixture.server.fail_next(
        "POST",
        OFFLINE_CLIENTS_PATH,
        Fault::Status(403, FORBIDDEN.into()),
    );
}

fn read_refusal(fixture: &Fixture, cx: &mut gpui_kit::VisualTestContext) -> Option<Refusal> {
    fixture.device.read_with(cx, |device, _| device.refusal())
}

fn settle_refusal(fixture: &Fixture, cx: &mut gpui_kit::VisualTestContext) {
    wait_until(cx, |cx| !is_registering(fixture, cx));
    wait_until(cx, |_| {
        !fixture.server.requests_to("GET", CLIENTS_PATH).is_empty()
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn a_refusal_below_the_device_limit_shows_no_prompt(cx: &mut TestAppContext) {
    let (fixture, cx) = open_device(cx, (true, false), |state| {
        state.add_authorized_client(2, "Phone");
    });
    refuse_registration(&fixture);

    set_loved_tracks_download(cx, true);
    settle_refusal(&fixture, cx);

    assert_eq!(
        read_refusal(&fixture, cx),
        Some(Refusal {
            sub_status: Some(6002),
            is_limit: false
        })
    );
    assert_eq!(read_prompt(&fixture, cx), None);
}

#[gpui_kit::test]
fn a_refusal_with_five_other_devices_opens_the_limit_prompt(cx: &mut TestAppContext) {
    let (fixture, cx) = open_device(cx, (true, false), |state| {
        for id in 0..OFFLINE_DEVICE_LIMIT as u64 {
            state.add_authorized_client(id + 2, "Phone");
        }
    });
    refuse_registration(&fixture);

    set_loved_tracks_download(cx, true);
    settle_refusal(&fixture, cx);

    assert_eq!(
        read_refusal(&fixture, cx),
        Some(Refusal {
            sub_status: Some(6002),
            is_limit: true
        })
    );
    assert_eq!(read_prompt(&fixture, cx), Some(DevicePrompt::DeviceLimit));
}

#[gpui_kit::test]
fn a_refusal_without_a_device_list_shows_no_prompt(cx: &mut TestAppContext) {
    let (fixture, cx) = open_device(cx, (true, false), |state| {
        for id in 0..OFFLINE_DEVICE_LIMIT as u64 {
            state.add_authorized_client(id + 2, "Phone");
        }
    });
    refuse_registration(&fixture);
    fixture
        .server
        .fail_every("GET", CLIENTS_PATH, Fault::Status(503, String::new()));

    set_loved_tracks_download(cx, true);
    settle_refusal(&fixture, cx);

    assert_eq!(
        read_refusal(&fixture, cx),
        Some(Refusal {
            sub_status: Some(6002),
            is_limit: false
        })
    );
    assert_eq!(read_prompt(&fixture, cx), None);
}
