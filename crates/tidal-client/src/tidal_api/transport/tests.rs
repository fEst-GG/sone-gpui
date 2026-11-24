use std::sync::{Arc, Mutex};

use fake_tidal::{FakeTidal, Fault};
use sone_core::{now_secs, ErrorKind};
use sone_net::proxy::{plan, HostCaps};
use sone_net::proxy_http::ProxiedHttp;
use sone_net::ProxySettings;

use super::{AuthTokens, BaseUrls, TidalClient};

const USER_ID: u64 = 1;
const CONCURRENT_REQUESTS: usize = 8;

fn make_tokens(access_token: &str) -> AuthTokens {
    AuthTokens {
        access_token: access_token.into(),
        refresh_token: "refresh".into(),
        expires_in: 3600,
        token_type: "Bearer".into(),
        user_id: Some(USER_ID),
        issued_at_secs: Some(now_secs()),
    }
}

fn connect(server: &FakeTidal, access_token: &str) -> TidalClient {
    let caps = HostCaps::assume_all_present();
    let direct = plan(&ProxySettings::default(), &caps).unwrap();
    let client = TidalClient::with_base_urls(
        ProxiedHttp::from_plan(&direct, &caps),
        BaseUrls {
            auth: server.url("/auth"),
            api_v1: server.url("/v1"),
            api_v2: server.url("/v2"),
            openapi: server.url("/openapi"),
        },
    );
    client.set_credentials("client", "secret");
    client.set_tokens(Some(make_tokens(access_token)));
    client
}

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
