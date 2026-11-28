use std::sync::{Arc, Mutex};

use fake_tidal::{FakeTidal, Fault};
use sone_core::{now_secs, ErrorKind, SoneError};

use super::super::test_support::{connect, connect_to, make_tokens, USER_ID};
use super::AuthTokens;
use crate::pkce::REDIRECT_URI;

const CONCURRENT_REQUESTS: usize = 8;

#[tokio::test]
async fn a_rejected_post_is_sent_again_after_one_refresh() {
    let server = FakeTidal::start().await;
    let client = connect(&server, "stale");
    let persisted_tokens = Arc::new(Mutex::new(Vec::new()));
    client.set_token_persist({
        let persisted_tokens = persisted_tokens.clone();
        Arc::new(move |tokens: &AuthTokens| persisted_tokens.lock().unwrap().push(tokens.clone()))
    });

    client.add_favorite_track(USER_ID, 7).await.unwrap();

    assert!(server.state().is_liked("tracks", 7));
    assert_eq!(server.state().refresh_count, 1);
    let persisted_tokens = persisted_tokens.lock().unwrap();
    assert_eq!(persisted_tokens.len(), 1);
    assert_eq!(persisted_tokens[0].access_token, "token-1");
    assert_eq!(persisted_tokens[0].user_id, Some(USER_ID));
    assert!(persisted_tokens[0].issued_at_secs.is_some());
}

#[tokio::test]
async fn an_openapi_write_keeps_its_idempotency_key_when_sent_again() {
    let server = FakeTidal::start().await;
    let client = connect(&server, "stale");

    client
        .create_playlist("Road", "", "UNLISTED")
        .await
        .unwrap();
    client
        .create_playlist("Home", "", "UNLISTED")
        .await
        .unwrap();

    let keys: Vec<String> = server
        .requests_to("POST", "/openapi/playlists")
        .iter()
        .map(|request| request.header("idempotency-key").unwrap().to_string())
        .collect();
    assert_eq!(keys.len(), 3);
    assert_eq!(keys[0], keys[1]);
    assert_ne!(keys[1], keys[2]);
}

#[tokio::test]
async fn concurrent_rejected_requests_share_one_refresh() {
    let server = FakeTidal::start().await;
    server.hold_unauthorized_until(CONCURRENT_REQUESTS);
    let client = connect(&server, "stale");

    let mut requests = tokio::task::JoinSet::new();
    for id in 0..CONCURRENT_REQUESTS as u64 {
        let client = client.clone();
        requests.spawn(async move { client.add_favorite_track(USER_ID, id).await });
    }
    while let Some(result) = requests.join_next().await {
        result.unwrap().unwrap();
    }

    assert_eq!(server.state().refresh_count, 1);
}

#[tokio::test]
async fn an_expiring_token_is_refreshed_before_the_request() {
    let server = FakeTidal::start().await;
    let client = connect(&server, "token-0");
    client.set_tokens(Some(AuthTokens {
        issued_at_secs: Some(now_secs() - 3590),
        ..make_tokens("token-0")
    }));

    client.add_favorite_track(USER_ID, 7).await.unwrap();

    assert_eq!(server.state().refresh_count, 1);
    assert_eq!(server.requests_to("POST", "/favorites/tracks").len(), 1);
}

#[tokio::test]
async fn a_token_of_unknown_age_is_used_until_it_is_rejected() {
    let server = FakeTidal::start().await;
    let client = connect(&server, "token-0");
    client.set_tokens(Some(AuthTokens {
        issued_at_secs: None,
        expires_in: 0,
        ..make_tokens("token-0")
    }));

    client.add_favorite_track(USER_ID, 7).await.unwrap();

    assert_eq!(server.state().refresh_count, 0);
}

#[tokio::test]
async fn a_playbackinfo_sub_status_is_not_answered_with_a_refresh() {
    let server = FakeTidal::start().await;
    let client = connect(&server, "token-0");
    server.fail_next(
        "GET",
        "/sessions",
        Fault::Status(401, r#"{"status":401,"subStatus":4005}"#.into()),
    );

    let error = client.get_session_info().await.unwrap_err();

    assert!(error.is_terminal_unplayable(), "{error}");
    assert_eq!(error.kind(), ErrorKind::Rejected);
    assert_eq!(server.state().refresh_count, 0);
    assert_eq!(server.requests_to("GET", "/sessions").len(), 1);
}

#[tokio::test]
async fn a_rejected_refresh_token_reports_an_expired_session() {
    let server = FakeTidal::start().await;
    let client = connect(&server, "stale");
    server.state().refresh_token = "another".into();

    let error = client.add_favorite_track(USER_ID, 7).await.unwrap_err();

    assert_eq!(error.kind(), ErrorKind::SessionExpired);
}

#[tokio::test]
async fn a_late_refresh_does_not_replace_another_session() {
    let server = FakeTidal::start().await;
    let client = connect(&server, "stale");
    let generation = super::read(&client.session.tokens).generation;
    client.set_tokens(Some(make_tokens("another")));

    let result = client.store_refreshed_tokens(generation, make_tokens("late"));

    assert_eq!(result.unwrap_err().kind(), ErrorKind::SessionExpired);
    assert_eq!(client.tokens().unwrap().access_token, "another");
}

#[tokio::test]
async fn a_rejected_request_is_not_sent_again_for_another_account() {
    let server = FakeTidal::start().await;
    server.hold_unauthorized_until(2);
    let client = connect(&server, "stale");
    let request = tokio::spawn({
        let client = client.clone();
        async move { client.add_favorite_track(USER_ID, 7).await }
    });
    server.wait_for_request("POST", "/favorites/tracks").await;

    client.set_tokens(Some(make_tokens("token-0")));
    server.release_unauthorized().await;

    let error = request.await.unwrap().unwrap_err();
    assert_eq!(error.kind(), ErrorKind::SessionExpired);
    assert!(!server.state().is_liked("tracks", 7));
}

#[tokio::test]
async fn concurrent_requests_share_a_failed_refresh() {
    let server = FakeTidal::start().await;
    server.hold_unauthorized_until(CONCURRENT_REQUESTS);
    server.state().refresh_token = "another".into();
    let client = connect(&server, "stale");

    let mut requests = tokio::task::JoinSet::new();
    for id in 0..CONCURRENT_REQUESTS as u64 {
        let client = client.clone();
        requests.spawn(async move { client.add_favorite_track(USER_ID, id).await });
    }
    let mut kinds = Vec::new();
    while let Some(result) = requests.join_next().await {
        kinds.push(result.unwrap().unwrap_err().kind());
    }

    assert_eq!(kinds, vec![ErrorKind::SessionExpired; CONCURRENT_REQUESTS]);
    assert!(server.requests_to("POST", "/auth/token").len() < CONCURRENT_REQUESTS);
}

#[tokio::test]
async fn failures_are_told_apart_by_kind() {
    let server = FakeTidal::start().await;
    let client = connect(&server, "token-0");
    for (status, kind) in [
        (412, ErrorKind::Conflict),
        (503, ErrorKind::Server),
        (404, ErrorKind::Rejected),
        (429, ErrorKind::RateLimited),
    ] {
        server.fail_next(
            "POST",
            "/favorites/tracks",
            Fault::Status(status, "{}".into()),
        );
        let error = client.add_favorite_track(USER_ID, 7).await.unwrap_err();
        assert_eq!(error.kind(), kind, "{error}");
    }
}

#[tokio::test]
async fn a_lost_answer_is_told_apart_from_a_request_that_was_never_sent() {
    let server = FakeTidal::start().await;
    let client = connect(&server, "token-0");
    server.fail_next("POST", "/favorites/tracks", Fault::DropAfterApply);

    let error = client.add_favorite_track(USER_ID, 7).await.unwrap_err();

    assert_eq!(error.kind(), ErrorKind::Interrupted);
    assert!(server.state().is_liked("tracks", 7));
}

#[tokio::test]
async fn a_malformed_credential_response_is_reported_without_its_tokens() {
    const SECRET: &str = "eyJsecret";
    let bodies = [
        format!(r#"{{"access_token":"{SECRET}","refresh_token":"{SECRET}"}}"#),
        format!(r#""{SECRET}""#),
        format!(r#"{{"access_token":"a","expires_in":"{SECRET}"}}"#),
        format!(r#"{{"access_token":"{SECRET}"#),
    ];
    let server = FakeTidal::start().await;
    for body in bodies {
        let client = connect(&server, "token-0");
        let fail_next = |path: &str| {
            server.fail_next("POST", path, Fault::Status(200, body.clone()));
        };
        fail_next("/auth/token");
        let refresh = client.refresh_token().await.map(|_| ()).unwrap_err();
        fail_next("/auth/device_authorization");
        let device_code = client.start_device_auth().await.map(|_| ()).unwrap_err();
        fail_next("/auth/token");
        let device_token = client.poll_device_token("c").await.map(|_| ()).unwrap_err();
        fail_next("/auth/token");
        let exchange = client.exchange_pkce_code("c", "v", "r").await;
        let pkce_token = exchange.map(|_| ()).unwrap_err();

        for error in [refresh, device_code, device_token, pkce_token] {
            assert_eq!(error.kind(), ErrorKind::Internal, "{error}");
            assert!(!error.to_string().contains(SECRET), "{error}");
        }
    }
}

#[tokio::test]
async fn a_pkce_code_is_exchanged_with_exactly_these_fields() {
    let server = FakeTidal::start().await;
    let client = connect(&server, "token-0");
    client.set_client_unique_key("SONE_00ff");
    let body = r#"{"access_token":"a","refresh_token":"r","expires_in":60,"token_type":"Bearer"}"#;
    server.fail_next("POST", "/auth/token", Fault::Status(200, body.into()));

    let tokens = client
        .exchange_pkce_code("co/de", "verifier", REDIRECT_URI)
        .await
        .unwrap();

    assert_eq!(tokens.refresh_token, "r");
    assert_eq!(
        server.requests_to("POST", "/auth/token")[0].body,
        "code=co%2Fde&client_id=client&grant_type=authorization_code\
         &redirect_uri=https%3A%2F%2Ftidal.com%2Fandroid%2Flogin%2Fauth\
         &scope=r_usr%2Bw_usr%2Bw_sub&code_verifier=verifier&client_unique_key=SONE_00ff"
    );
}

#[tokio::test]
async fn a_device_code_is_polled_with_the_client_unique_key() {
    let server = FakeTidal::start().await;
    let client = connect(&server, "token-0");
    client.set_client_unique_key("SONE_00ff");
    let body = r#"{"access_token":"a","refresh_token":"r","expires_in":60,"token_type":"Bearer"}"#;
    server.fail_next("POST", "/auth/token", Fault::Status(200, body.into()));

    client.poll_device_token("co/de").await.map(|_| ()).unwrap();

    assert_eq!(
        server.requests_to("POST", "/auth/token")[0].body,
        "client_id=client&device_code=co%2Fde\
         &grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Adevice_code\
         &scope=r_usr+w_usr+w_sub&client_secret=secret&client_unique_key=SONE_00ff"
    );
}

#[tokio::test]
async fn an_unparsable_body_stays_out_of_the_error() {
    let server = FakeTidal::start().await;
    let client = connect(&server, "token-0");
    let body = format!("x{}", "П".repeat(400));
    server.fail_next("GET", "/albums/7", Fault::Status(200, body));

    let error = client.get_album_detail(7).await.map(|_| ()).unwrap_err();

    assert!(matches!(error, SoneError::Parse(_)), "{error}");
    assert!(!error.to_string().contains('П'), "{error}");
}

#[tokio::test]
async fn a_field_of_the_wrong_type_does_not_quote_its_value() {
    let server = FakeTidal::start().await;
    let client = connect(&server, "token-0");
    let body = r#"{"id":"someone@example.com","title":"Album"}"#;
    server.fail_next("GET", "/albums/7", Fault::Status(200, body.into()));

    let error = client.get_album_detail(7).await.map(|_| ()).unwrap_err();

    assert!(matches!(error, SoneError::Parse(_)), "{error}");
    assert!(!error.to_string().contains("someone"), "{error}");
}

#[tokio::test]
async fn a_network_failure_does_not_name_the_user_in_its_message() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    let client = connect_to(&origin, "token-0");

    let error = client.add_favorite_track(4242, 7).await.unwrap_err();

    let message = format!("{error} {error:?}");
    assert!(matches!(error, SoneError::Network(_)));
    assert!(!message.contains("4242"), "{message}");
    assert!(!message.contains("127.0.0.1"), "{message}");
}
