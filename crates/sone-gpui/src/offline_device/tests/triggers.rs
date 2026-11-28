use fake_tidal::Fault;
use gpui_kit::TestAppContext;
use sone_store::OfflineCollection;
use tidal_client::tidal_api::FavoriteKind;

use super::{
    click, is_authorized, is_registering, open_device, read_prompt, set_loved_tracks_download,
    OFFLINE_CLIENTS_PATH,
};
use crate::collection::test_support::wait_until;
use crate::collection::toggle_favorite;
use crate::offline::Downloads;

#[gpui_kit::test]
fn liking_a_track_registers_when_liked_tracks_download(cx: &mut TestAppContext) {
    let (fixture, cx) = open_device(cx, (false, false), |_| {});
    set_loved_tracks_download(cx, true);
    wait_until(cx, |cx| {
        cx.update(|_, cx| {
            Downloads::global(cx)
                .read(cx)
                .is_enabled(&OfflineCollection::LovedTracks)
        })
    });
    fixture
        .device
        .update(cx, |device, _| device.is_enabled = true);

    cx.update(|_, cx| toggle_favorite(FavoriteKind::Album, "9", None, "", cx));
    cx.run_until_parked();
    assert!(fixture
        .server
        .requests_to("POST", OFFLINE_CLIENTS_PATH)
        .is_empty());
    cx.update(|_, cx| toggle_favorite(FavoriteKind::Track, "5", None, "", cx));
    wait_until(cx, |_| is_authorized(&fixture));

    assert_eq!(
        fixture
            .server
            .requests_to("POST", OFFLINE_CLIENTS_PATH)
            .len(),
        1
    );
}

#[gpui_kit::test]
fn turning_the_switch_on_waits_for_a_download(cx: &mut TestAppContext) {
    let (fixture, cx) = open_device(cx, (false, false), |_| {});

    click(cx, "offline-device-switch");
    cx.run_until_parked();
    assert!(fixture
        .server
        .requests_to("POST", OFFLINE_CLIENTS_PATH)
        .is_empty());
    set_loved_tracks_download(cx, true);
    wait_until(cx, |cx| !is_registering(&fixture, cx));

    assert_eq!(
        fixture
            .server
            .requests_to("POST", OFFLINE_CLIENTS_PATH)
            .len(),
        1
    );
}

#[gpui_kit::test]
fn a_session_without_a_client_retries_without_the_limit_prompt(cx: &mut TestAppContext) {
    let (fixture, cx) = open_device(cx, (true, false), |_| {});
    let body = r#"{"userId":1,"countryCode":"DE","sessionId":"s"}"#;
    fixture
        .server
        .fail_every("GET", "/v1/sessions", Fault::Status(200, body.into()));

    set_loved_tracks_download(cx, true);
    wait_until(cx, |cx| !is_registering(&fixture, cx));

    let is_refused = fixture
        .device
        .read_with(cx, |device, _| device.is_refused());
    assert!(!is_refused);
    assert_eq!(read_prompt(&fixture, cx), None);
    assert!(fixture
        .server
        .requests_to("POST", OFFLINE_CLIENTS_PATH)
        .is_empty());
}
