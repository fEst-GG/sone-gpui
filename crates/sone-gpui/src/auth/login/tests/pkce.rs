use tidal_client::embedded_config;
use tidal_client::settings::AuthMethod;

use super::super::pkce::INVALID_GRANT_MESSAGE;
use super::super::Step;
use super::*;

struct AttemptSecrets {
    code_verifier: String,
    client_unique_key: String,
}

fn read_attempt(fixture: &Fixture, cx: &mut VisualTestContext) -> AttemptSecrets {
    let client_unique_key = read_settings(cx).client_unique_key;
    fixture.login.read_with(cx, |login, _| {
        let params = &login.pkce_attempt.as_ref().unwrap().params;
        AttemptSecrets {
            code_verifier: params.code_verifier.clone(),
            client_unique_key,
        }
    })
}

fn type_redirect_url(fixture: &Fixture, cx: &mut VisualTestContext, text: &str) {
    let text = text.to_string();
    cx.update(|window, cx| {
        let inputs = fixture.login.read(cx).inputs.as_ref().unwrap();
        let input = inputs.redirect_url.clone();
        input.update(cx, |input, cx| input.set_value(text, window, cx));
    });
    cx.run_until_parked();
    draw(cx);
}

fn read_redirect_url(fixture: &Fixture, cx: &mut VisualTestContext) -> String {
    fixture.login.read_with(cx, |login, cx| {
        let inputs = login.inputs.as_ref().unwrap();
        inputs.redirect_url.read(cx).value().to_string()
    })
}

fn read_error(fixture: &Fixture, cx: &mut VisualTestContext) -> Option<String> {
    fixture.login.read_with(cx, |login, _| {
        login.error.as_ref().map(|error| error.to_string())
    })
}

fn is_pending(fixture: &Fixture, cx: &mut VisualTestContext) -> bool {
    fixture
        .login
        .read_with(cx, |login, _| matches!(login.step, Step::PkcePending))
}

fn script_exchange(server: &FakeTidal, status: u16, body: serde_json::Value) {
    server.fail_next(
        "POST",
        "/auth/token",
        Fault::Status(status, body.to_string()),
    );
}

fn make_token_body() -> serde_json::Value {
    json!({
        "access_token": "token-0",
        "refresh_token": "pkce-refresh",
        "expires_in": 3600,
        "token_type": "Bearer",
        "user_id": 1,
    })
}

fn build_exchange_body(client_id: &str, code: &str, attempt: &AttemptSecrets) -> String {
    let AttemptSecrets {
        code_verifier,
        client_unique_key,
    } = attempt;
    format!(
        "code={code}&client_id={client_id}&grant_type=authorization_code\
         &redirect_uri=https%3A%2F%2Ftidal.com%2Fandroid%2Flogin%2Fauth\
         &scope=r_usr%2Bw_usr%2Bw_sub&code_verifier={code_verifier}\
         &client_unique_key={client_unique_key}"
    )
}

#[gpui_kit::test]
fn signing_in_through_the_browser_exchanges_the_pasted_code(cx: &mut TestAppContext) {
    let (fixture, cx) = open_login(cx);
    script_exchange(&fixture.server, 200, make_token_body());
    cx.update(|_, cx| {
        let file = &AppState::global(cx).settings_file;
        file.update(|stored| stored.legacy_auth_notice_count = 2)
            .unwrap();
    });

    click(cx, "sign-in-with-tidal");
    let attempt = read_attempt(&fixture, cx);
    let opened_url = cx.opened_url().unwrap();
    assert!(opened_url.starts_with("https://login.tidal.com/authorize?"));
    assert!(opened_url.contains(&format!("client_id={}&", embedded_config::stream_key_c())));
    assert!(!opened_url.contains(&attempt.code_verifier));
    assert!(attempt.client_unique_key.starts_with("SONE_"));
    assert!(opened_url.contains(&format!(
        "&client_unique_key={}&",
        attempt.client_unique_key
    )));
    type_redirect_url(
        &fixture,
        cx,
        "https://tidal.com/android/login/auth?code=c0de&state=na",
    );
    click(cx, "login-complete");
    wait_until(cx, |_| !fixture.signed_in.borrow().is_empty());

    assert_eq!(fixture.signed_in.borrow().as_slice(), [Some(1)]);
    assert_eq!(
        fixture.server.requests_to("POST", "/auth/token")[0].body,
        build_exchange_body(&embedded_config::stream_key_c(), "c0de", &attempt)
    );
    let stored_settings = read_settings(cx);
    assert_eq!(stored_settings.auth_method, AuthMethod::Pkce);
    assert_eq!(stored_settings.legacy_auth_notice_count, 0);
    assert_eq!(
        (
            stored_settings.client_id.as_str(),
            stored_settings.client_secret.as_str()
        ),
        ("", "")
    );
    let stored_text = serde_json::to_string(&stored_settings).unwrap();
    assert!(stored_text.contains("pkce-refresh"));
    assert!(!stored_text.contains(&attempt.code_verifier));
    assert!(!stored_text.contains("c0de"));
}

#[gpui_kit::test]
fn a_pkce_login_with_custom_credentials_keeps_them(cx: &mut TestAppContext) {
    let (fixture, cx) = open_advanced(cx);
    script_exchange(&fixture.server, 200, make_token_body());
    click(cx, "login-method-pkce");
    fill(
        &fixture,
        cx,
        [("", "typed&id"), ("", "typed-secret"), ("", ""), ("", "")],
    );

    click(cx, "login-custom-pkce");
    let attempt = read_attempt(&fixture, cx);
    assert!(cx.opened_url().unwrap().contains("client_id=typed%26id&"));
    type_redirect_url(
        &fixture,
        cx,
        "https://tidal.com/android/login/auth?code=c0de",
    );
    click(cx, "login-complete");
    wait_until(cx, |_| !fixture.signed_in.borrow().is_empty());

    assert_eq!(
        fixture.server.requests_to("POST", "/auth/token")[0].body,
        build_exchange_body("typed%26id", "c0de", &attempt)
    );
    let stored_settings = read_settings(cx);
    assert_eq!(stored_settings.auth_method, AuthMethod::Pkce);
    assert_eq!(
        (
            stored_settings.client_id.as_str(),
            stored_settings.client_secret.as_str()
        ),
        ("typed&id", "typed-secret")
    );
}

#[gpui_kit::test]
fn the_custom_pkce_button_waits_for_both_credentials(cx: &mut TestAppContext) {
    let (fixture, cx) = open_advanced(cx);
    click(cx, "login-method-pkce");

    for (client_id, client_secret) in [("", ""), ("typed-id", " "), ("", "typed-secret")] {
        fill(
            &fixture,
            cx,
            [("", client_id), ("", client_secret), ("", ""), ("", "")],
        );
        click(cx, "login-custom-pkce");
        assert!(!is_pending(&fixture, cx));
        assert_eq!(cx.opened_url(), None);
    }

    for (client_id, client_secret, message) in [
        ("", "typed-secret", "Client ID is required."),
        ("typed-id", "", "Client Secret is required for PKCE."),
    ] {
        fill(
            &fixture,
            cx,
            [("", client_id), ("", client_secret), ("", ""), ("", "")],
        );
        let login = fixture.login.clone();
        cx.update(|window, cx| {
            login.update(cx, |login, cx| login.start_custom_pkce(window, cx));
        });
        assert_eq!(read_error(&fixture, cx).as_deref(), Some(message));
    }
}

#[gpui_kit::test]
fn a_pasted_text_without_a_usable_code_is_explained_and_sends_nothing(cx: &mut TestAppContext) {
    let (fixture, cx) = open_login(cx);
    click(cx, "sign-in-with-tidal");
    click(cx, "login-complete");
    assert_eq!(read_error(&fixture, cx), None);

    for (text, message) in [
        (
            "c0de-without-a-url",
            "This is not the redirect URL. It starts with https://tidal.com/android/login/auth.",
        ),
        (
            "https://example.org/android/login/auth?code=c0de",
            "This is not the redirect URL. It starts with https://tidal.com/android/login/auth.",
        ),
        (
            "https://tidal.com/android/login/auth?state=na",
            "Could not find authorization code in the URL.",
        ),
        (
            "https://tidal.com/android/login/auth?error=access_denied&error_description=Not+allowed",
            "TIDAL refused the sign-in: Not allowed",
        ),
    ] {
        type_redirect_url(&fixture, cx, text);
        click(cx, "login-complete");
        assert_eq!(read_error(&fixture, cx).as_deref(), Some(message));
        assert!(is_shown(cx, "login-error"));
        assert!(is_pending(&fixture, cx));
    }

    assert!(fixture.server.requests_to("POST", "/auth/token").is_empty());
}

#[gpui_kit::test]
fn a_url_from_another_attempt_is_refused_and_the_right_one_still_works(cx: &mut TestAppContext) {
    let (fixture, cx) = open_login(cx);
    script_exchange(
        &fixture.server,
        400,
        json!({ "status": 400, "error": "invalid_grant" }),
    );
    click(cx, "sign-in-with-tidal");
    let abandoned_attempt = read_attempt(&fixture, cx);
    type_redirect_url(
        &fixture,
        cx,
        "https://tidal.com/android/login/auth?code=old",
    );
    click(cx, "cancel-login");
    assert_eq!(read_redirect_url(&fixture, cx), "");
    click(cx, "sign-in-with-tidal");
    let attempt = read_attempt(&fixture, cx);
    assert_ne!(attempt.code_verifier, abandoned_attempt.code_verifier);

    type_redirect_url(
        &fixture,
        cx,
        "https://tidal.com/android/login/auth?code=old",
    );
    click(cx, "login-complete");
    wait_until(cx, |cx| read_error(&fixture, cx).is_some());

    assert_eq!(
        read_error(&fixture, cx).as_deref(),
        Some(INVALID_GRANT_MESSAGE)
    );
    assert!(is_pending(&fixture, cx));
    assert!(is_shown(cx, "login-error"));
    assert!(fixture.signed_in.borrow().is_empty());
    assert!(read_settings(cx).auth_tokens.is_none());

    script_exchange(&fixture.server, 200, make_token_body());
    cx.write_to_clipboard(ClipboardItem::new_string(
        "https://tidal.com/android/login/auth?code=new".into(),
    ));
    click(cx, "login-paste-redirect");
    assert_eq!(read_error(&fixture, cx), None);
    click(cx, "login-complete");
    wait_until(cx, |_| !fixture.signed_in.borrow().is_empty());

    let requests = fixture.server.requests_to("POST", "/auth/token");
    let client_id = embedded_config::stream_key_c();
    assert_eq!(
        requests
            .iter()
            .map(|request| request.body.clone())
            .collect::<Vec<_>>(),
        [
            build_exchange_body(&client_id, "old", &attempt),
            build_exchange_body(&client_id, "new", &attempt),
        ]
    );
}

#[gpui_kit::test]
fn a_rejected_client_ends_the_attempt_and_offers_custom_credentials(cx: &mut TestAppContext) {
    let (fixture, cx) = open_login(cx);
    script_exchange(
        &fixture.server,
        401,
        json!({ "status": 401, "error": "invalid_client" }),
    );
    click(cx, "sign-in-with-tidal");
    type_redirect_url(
        &fixture,
        cx,
        "https://tidal.com/android/login/auth?code=c0de",
    );

    click(cx, "login-complete");
    wait_until(cx, |cx| read_error(&fixture, cx).is_some());

    assert!(!is_pending(&fixture, cx));
    click(cx, "use-custom-credentials");
    assert!(is_shown(cx, "login-client-id"));
}

#[gpui_kit::test]
fn a_pkce_login_replaces_a_code_request_that_is_still_under_way(cx: &mut TestAppContext) {
    let (fixture, cx) = open_advanced(cx);
    fill(
        &fixture,
        cx,
        [("", "typed-id"), ("", "typed-secret"), ("", ""), ("", "")],
    );
    let login = fixture.login.clone();

    cx.update(|window, cx| {
        login.update(cx, |login, cx| {
            login.start_custom_login_code(cx);
            login.start_custom_pkce(window, cx);
        })
    });

    assert!(is_pending(&fixture, cx));
    assert!(fixture
        .login
        .read_with(cx, |login, _| login.poll_task.is_none()));
    assert!(cx.opened_url().unwrap().contains("client_id=typed-id&"));
}

#[gpui_kit::test]
fn a_lost_connection_or_a_refusal_on_the_way_returns_to_the_pasted_url(cx: &mut TestAppContext) {
    let (fixture, cx) = open_login(cx);
    click(cx, "sign-in-with-tidal");
    let redirect_url = "https://tidal.com/android/login/auth?code=c0de";
    type_redirect_url(&fixture, cx, redirect_url);

    for fault in [
        Fault::DropBeforeApply,
        Fault::Status(403, "<html>blocked by the proxy</html>".into()),
    ] {
        fixture.server.fail_next("POST", "/auth/token", fault);
        click(cx, "login-complete");
        wait_until(cx, |cx| read_error(&fixture, cx).is_some());

        assert!(is_pending(&fixture, cx));
        assert_eq!(read_redirect_url(&fixture, cx), redirect_url);
        let error = read_error(&fixture, cx).unwrap();
        assert!(!error.contains(&read_attempt(&fixture, cx).code_verifier));
    }
}

#[gpui_kit::test]
fn enter_completes_the_login(cx: &mut TestAppContext) {
    let (fixture, cx) = open_login(cx);
    script_exchange(&fixture.server, 200, make_token_body());
    click(cx, "sign-in-with-tidal");
    cx.write_to_clipboard(ClipboardItem::new_string(
        "https://tidal.com/android/login/auth?code=c0de".into(),
    ));
    click(cx, "login-paste-redirect");
    click(cx, "login-redirect-url");

    cx.simulate_keystrokes("enter");
    wait_until(cx, |_| !fixture.signed_in.borrow().is_empty());

    assert_eq!(fixture.server.requests_to("POST", "/auth/token").len(), 1);
}

#[gpui_kit::test]
fn a_url_is_not_read_again_while_its_code_is_exchanged(cx: &mut TestAppContext) {
    let (fixture, cx) = open_login(cx);
    click(cx, "sign-in-with-tidal");
    type_redirect_url(&fixture, cx, "not a url");

    fixture.login.update(cx, |login, cx| {
        login.step = Step::CodeExchange;
        login.submit_redirect_url(cx);
    });

    assert_eq!(read_error(&fixture, cx), None);
}

#[gpui_kit::test]
fn the_authorize_page_can_be_opened_again(cx: &mut TestAppContext) {
    let (fixture, cx) = open_login(cx);
    click(cx, "sign-in-with-tidal");
    let opened_url = cx.opened_url();
    cx.update(|_, cx| cx.open_url("https://example.org"));
    type_redirect_url(&fixture, cx, "not a url");
    click(cx, "login-complete");
    assert!(read_error(&fixture, cx).is_some());

    click(cx, "login-reopen");

    assert_eq!(cx.opened_url(), opened_url);
    assert_eq!(read_error(&fixture, cx), None);
}

#[gpui_kit::test]
fn the_tabs_switch_the_simple_method_and_clear_the_error(cx: &mut TestAppContext) {
    let (fixture, cx) = open_login(cx);
    assert!(is_shown(cx, "sign-in-with-tidal"));
    assert!(!is_shown(cx, "get-login-code"));
    fixture
        .login
        .update(cx, |login, cx| login.fail_with("boom".into(), cx));

    click(cx, "login-tab-code");
    assert!(is_shown(cx, "get-login-code"));
    assert!(!is_shown(cx, "sign-in-with-tidal"));
    assert!(!is_shown(cx, "login-error"));

    click(cx, "login-tab-pkce");
    assert!(is_shown(cx, "sign-in-with-tidal"));
}
