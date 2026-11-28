use fake_tidal::{FakeTidal, Fault, OFFLINE_DEVICE_LIMIT};
use sone_core::ErrorKind;

use super::super::test_support::connect;
use super::TidalDevice;

#[tokio::test]
async fn the_session_info_keeps_the_client_of_the_session() {
    let server = FakeTidal::start().await;
    let client = connect(&server, "token-0");

    client.get_session_info().await.unwrap();

    assert_eq!(
        client.session_device(),
        Some(TidalDevice {
            id: 501,
            name: "1_1_SONE".into(),
            is_authorized_for_offline: false,
            authorized_for_offline_date: None,
        })
    );
    client.set_tokens(None);
    assert_eq!(client.session_device(), None);
}

#[tokio::test]
async fn a_client_of_an_unknown_shape_leaves_the_rest_of_the_session_readable() {
    let server = FakeTidal::start().await;
    let client = connect(&server, "token-0");
    let body = r#"{"userId":1,"countryCode":"NO","sessionId":"s","client":{"id":"x","name":null}}"#;
    client.get_session_info().await.unwrap();
    server.fail_next("GET", "/v1/sessions", Fault::Status(200, body.into()));

    let user_id = client.get_session_info().await.unwrap();

    assert_eq!(user_id, 1);
    assert_eq!(client.country_code(), "NO");
    assert_eq!(client.session_device(), None);
}

#[tokio::test]
async fn registration_authorizes_the_session_client_by_name_and_reads_the_session_again() {
    let server = FakeTidal::start().await;
    let client = connect(&server, "token-0");

    let device = client
        .register_offline_device("SONE on desk")
        .await
        .unwrap();

    let post_requests = server.requests_to("POST", "/clients/offline");
    assert_eq!(post_requests.len(), 1);
    assert_eq!(post_requests[0].path, "/v1/users/1/clients/offline");
    assert_eq!(post_requests[0].body, "clientId=501&name=SONE+on+desk");
    assert_eq!(server.requests_to("GET", "/v1/sessions").len(), 2);
    assert!(device.is_authorized_for_offline);
    assert_eq!(device.name, "SONE on desk");
    assert_eq!(client.session_device(), Some(device));
}

#[tokio::test]
async fn a_registration_counts_when_the_session_cannot_be_read_again() {
    let server = FakeTidal::start().await;
    let client = connect(&server, "token-0");
    client.get_session_info().await.unwrap();
    server.fail_next("GET", "/v1/sessions", Fault::Status(503, String::new()));

    let device = client
        .register_offline_device("SONE on desk")
        .await
        .unwrap();

    assert!(device.is_authorized_for_offline);
    assert_eq!(device.name, "SONE on desk");
    assert_eq!(client.session_device(), Some(device));
}

#[tokio::test]
async fn a_registration_trusts_a_session_that_still_says_unauthorized() {
    let server = FakeTidal::start().await;
    let client = connect(&server, "token-0");
    client.get_session_info().await.unwrap();
    let body = r#"{"userId":1,"client":{"id":501,"name":"1_1_SONE","authorizedForOffline":false}}"#;
    server.fail_next("GET", "/v1/sessions", Fault::Status(200, body.into()));

    let device = client.register_offline_device("SONE").await.unwrap();

    assert!(!device.is_authorized_for_offline);
    assert_eq!(client.session_device(), Some(device));
}

#[tokio::test]
async fn an_authorized_client_is_not_registered_again() {
    let server = FakeTidal::start().await;
    server.state().clients[0].is_authorized_for_offline = true;
    let client = connect(&server, "token-0");

    let device = client
        .register_offline_device("SONE on desk")
        .await
        .unwrap();

    assert!(device.is_authorized_for_offline);
    assert!(server.requests_to("POST", "/clients/offline").is_empty());
}

#[tokio::test]
async fn the_device_limit_is_a_rejection_and_a_lost_connection_an_interruption() {
    let server = FakeTidal::start().await;
    for id in 0..OFFLINE_DEVICE_LIMIT as u64 {
        server.state().add_authorized_client(id, "Phone");
    }
    let client = connect(&server, "token-0");

    let limit_error = client.register_offline_device("SONE").await.unwrap_err();
    server.fail_next("POST", "/clients/offline", Fault::DropBeforeApply);
    let lost_connection_error = client.register_offline_device("SONE").await.unwrap_err();

    assert_eq!(limit_error.kind(), ErrorKind::Rejected);
    assert_eq!(lost_connection_error.kind(), ErrorKind::Interrupted);
    assert_eq!(
        client.session_device().map(|d| d.is_authorized_for_offline),
        Some(false)
    );
}

#[tokio::test]
async fn deregistration_reads_the_session_again_and_deletes_only_an_authorized_client() {
    let server = FakeTidal::start().await;
    let client = connect(&server, "token-0");

    client.deregister_offline_device().await.unwrap();
    assert!(server.requests_to("DELETE", "/clients/offline").is_empty());
    server.state().clients[0].is_authorized_for_offline = true;
    client.deregister_offline_device().await.unwrap();

    assert_eq!(server.requests_to("GET", "/v1/sessions").len(), 2);
    let delete_requests = server.requests_to("DELETE", "/clients/offline");
    assert_eq!(delete_requests.len(), 1);
    assert_eq!(delete_requests[0].path, "/v1/users/1/clients/offline/501");
    assert!(
        !server
            .state()
            .session_client()
            .unwrap()
            .is_authorized_for_offline
    );
}

#[tokio::test]
async fn the_authorized_devices_are_listed_and_one_is_deauthorized() {
    let server = FakeTidal::start().await;
    server.state().add_authorized_client(7, "Phone");
    server.state().clients[0].is_authorized_for_offline = true;
    let client = connect(&server, "token-0");
    client.get_session_info().await.unwrap();

    let devices = client.fetch_authorized_devices(1).await.unwrap();
    client.deauthorize_offline_device(501).await.unwrap();

    let ids: Vec<u64> = devices.iter().map(|device| device.id).collect();
    assert_eq!(ids, [501, 7]);
    assert_eq!(
        devices[1].authorized_for_offline_date.as_deref(),
        Some("2026-01-01T00:00:01.000+0000")
    );
    let list_request = &server.requests_to("GET", "/clients")[0];
    assert_eq!(list_request.raw_query, "filter=AUTHORIZED&limit=50");
    let delete_requests = server.requests_to("DELETE", "/clients/offline");
    assert_eq!(delete_requests[0].path, "/v1/users/1/clients/offline/501");
    assert_eq!(
        client.session_device().map(|d| d.is_authorized_for_offline),
        Some(false)
    );
    assert!(
        !server
            .state()
            .session_client()
            .unwrap()
            .is_authorized_for_offline
    );
}

#[tokio::test]
async fn a_session_without_a_client_deregisters_the_known_one() {
    let server = FakeTidal::start().await;
    server.state().clients[0].is_authorized_for_offline = true;
    let client = connect(&server, "token-0");
    client.get_session_info().await.unwrap();
    let body = r#"{"userId":1,"countryCode":"DE","sessionId":"s"}"#;
    server.fail_next("GET", "/v1/sessions", Fault::Status(200, body.into()));

    client.deregister_offline_device().await.unwrap();

    let delete_requests = server.requests_to("DELETE", "/clients/offline");
    assert_eq!(delete_requests.len(), 1);
    assert_eq!(delete_requests[0].path, "/v1/users/1/clients/offline/501");
}
