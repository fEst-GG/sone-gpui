use super::*;

#[gpui_kit::test]
fn signing_out_closes_the_socket(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    sign_in(&fixture, cx);

    fixture.player.update(cx, |player, cx| player.sign_out(cx));

    wait_until(cx, |_| fixture.server.socket().closed_count() == 1);
}

#[gpui_kit::test]
fn a_rejected_session_closes_the_socket(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    sign_in(&fixture, cx);
    let client = cx.update(|_, cx| AppState::global(cx).tidal_client.clone());
    let mut rejected_tokens = client.tokens().unwrap();
    rejected_tokens.access_token = "stale_tokens".into();
    rejected_tokens.refresh_token = "revoked".into();
    client.set_tokens(Some(rejected_tokens));

    let session = cx.update(|_, cx| check_session(cx));
    cx.spawn(async move |_| {
        session.await;
    })
    .detach();

    wait_until(cx, |_| fixture.server.socket().closed_count() == 1);
}

#[gpui_kit::test]
fn a_refreshed_token_reconnects(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    sign_in(&fixture, cx);
    let state_client = cx.update(|_, cx| {
        let state = AppState::global(cx);
        let settings = tidal_client::settings::Settings {
            auth_tokens: state.tidal_client.tokens(),
            ..Default::default()
        };
        crate::auth::configure_client(
            &state.tidal_client,
            &settings,
            state.settings_path.clone(),
            state.crypto.clone(),
            state.privileges.clone(),
        );
        state.tidal_client.clone()
    });
    let mut stale_tokens = state_client.tokens().unwrap();
    stale_tokens.access_token = "stale_tokens".into();
    state_client.set_tokens(Some(stale_tokens));

    let session = cx.update(|_, cx| check_session(cx));
    cx.spawn(async move |_| {
        session.await;
    })
    .detach();

    wait_until(cx, |_| fixture.server.socket().connection_count() == 2);
}

#[gpui_kit::test]
fn an_unconfirmed_session_still_opens_the_socket_with_its_session_id(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.server.fail_next(
        "GET",
        "/v1/sessions",
        fake_tidal::Fault::Status(500, "{}".into()),
    );

    let session = cx.update(|_, cx| check_session(cx));
    cx.spawn(async move |_| {
        session.await;
    })
    .detach();

    wait_until(cx, |_| fixture.server.socket().connection_count() == 1);
    let requests = fixture.server.requests_to("POST", "/v1/rt/connect");
    assert_eq!(requests[0].query("sessionId"), "own-session");
}
