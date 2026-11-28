use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use fake_tidal::{FakeTidal, Fault};
use gpui_kit::base::Root;
use gpui_kit::{px, size, AppContext, ClipboardItem, Entity, TestAppContext, VisualTestContext};
use serde_json::json;
use sone_core::SoneError;

use super::device::ensure_url;
use super::{is_credential_related, Login, SignedIn, View};
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::backend::AppState;
use crate::collection::test_support::{connect_library, wait_until};

mod device;
mod pkce;

struct Fixture {
    login: Entity<Login>,
    server: FakeTidal,
    signed_in: Rc<RefCell<Vec<Option<u64>>>>,
}

fn open_login(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    let server = connect_library(cx, |_| {});
    cx.update(|cx| apply_theme(DEFAULT_THEME, cx));
    let login = cx.new(|_| Login::new());
    let signed_in = Rc::new(RefCell::new(Vec::new()));
    let sink = signed_in.clone();
    cx.update(|cx| {
        cx.subscribe(&login, move |_, event: &SignedIn, _| {
            sink.borrow_mut().push(event.user_id)
        })
        .detach()
    });
    let view = login.clone();
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(view, window, cx));
    cx.simulate_resize(size(px(1200.), px(1400.)));
    draw(cx);
    (
        Fixture {
            login,
            server,
            signed_in,
        },
        cx,
    )
}

fn open_advanced(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    let (fixture, cx) = open_login(cx);
    click(cx, "login-custom-credentials");
    (fixture, cx)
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
    cx.simulate_click(position, Default::default());
    draw(cx);
}

fn fill(fixture: &Fixture, cx: &mut VisualTestContext, texts: [(&str, &str); 4]) {
    let [client_id, client_secret, curl, response] = texts.map(|(_, text)| text.to_string());
    cx.update(|window, cx| {
        let inputs = fixture.login.read(cx).inputs.as_ref().unwrap();
        let targets = [
            (inputs.client_id.clone(), client_id),
            (inputs.client_secret.clone(), client_secret),
            (inputs.curl.clone(), curl),
            (inputs.response.clone(), response),
        ];
        for (input, text) in targets {
            input.update(cx, |input, cx| input.set_value(text, window, cx));
        }
    });
    cx.run_until_parked();
    draw(cx);
}

fn read_settings(cx: &mut VisualTestContext) -> tidal_client::settings::Settings {
    cx.update(|_, cx| AppState::global(cx).settings_file.load().unwrap())
}

fn script_device_login(server: &FakeTidal) {
    server.fail_next(
        "POST",
        "device_authorization",
        Fault::Status(
            200,
            json!({
                "deviceCode": "device",
                "userCode": "ABC123",
                "verificationUri": "link.tidal.com",
                "verificationUriComplete": "link.tidal.com/ABC123",
                "expiresIn": 300,
                "interval": 5,
            })
            .to_string(),
        ),
    );
    server.fail_next(
        "POST",
        "/auth/token",
        Fault::Status(
            200,
            json!({
                "access_token": "token-0",
                "refresh_token": "refresh",
                "expires_in": 3600,
                "token_type": "Bearer",
                "user_id": 1,
            })
            .to_string(),
        ),
    );
}

#[test]
fn a_bare_host_gets_an_https_scheme() {
    assert_eq!(
        ensure_url("link.tidal.com/ABCDE"),
        "https://link.tidal.com/ABCDE"
    );
    assert_eq!(
        ensure_url("https://link.tidal.com"),
        "https://link.tidal.com"
    );
}

#[test]
fn only_a_rejected_client_counts_as_a_credential_error() {
    let api = |status, body: &str| SoneError::Api {
        status,
        body: body.into(),
    };

    assert!(is_credential_related(&api(401, "")));
    assert!(is_credential_related(&api(403, "")));
    assert!(is_credential_related(&api(
        400,
        "{\"error\":\"invalid_client\"}"
    )));
    assert!(is_credential_related(&api(404, "client abc not found")));
    assert!(!is_credential_related(&api(500, "boom")));
    assert!(!is_credential_related(&SoneError::Network("down".into())));
}

#[gpui_kit::test]
fn the_custom_credentials_open_from_the_simple_view_and_lead_back(cx: &mut TestAppContext) {
    let (_, cx) = open_login(cx);
    assert!(is_shown(cx, "sign-in-with-tidal"));
    assert!(!is_shown(cx, "login-client-id"));

    click(cx, "login-custom-credentials");
    assert!(is_shown(cx, "login-client-id"));
    assert!(!is_shown(cx, "sign-in-with-tidal"));

    click(cx, "login-back");
    assert!(is_shown(cx, "sign-in-with-tidal"));
}

#[gpui_kit::test]
fn the_embedded_login_code_is_not_kept_in_the_settings(cx: &mut TestAppContext) {
    let (fixture, cx) = open_login(cx);
    script_device_login(&fixture.server);

    click(cx, "login-tab-code");
    click(cx, "get-login-code");
    wait_until(cx, |cx| {
        fixture.login.read_with(cx, |login, _| {
            matches!(login.step, super::Step::DevicePending { .. })
        })
    });
    cx.executor().advance_clock(Duration::from_secs(5));
    wait_until(cx, |_| !fixture.signed_in.borrow().is_empty());

    let stored_settings = read_settings(cx);
    assert_eq!(
        (
            stored_settings.client_id.as_str(),
            stored_settings.client_secret.as_str()
        ),
        ("", "")
    );
    assert_eq!(
        stored_settings.auth_tokens.unwrap().refresh_token,
        "refresh"
    );
}

#[gpui_kit::test]
fn the_secret_is_masked_until_the_eye_is_clicked(cx: &mut TestAppContext) {
    let (fixture, cx) = open_advanced(cx);
    let is_masked = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            !fixture
                .login
                .read(cx)
                .inputs
                .as_ref()
                .unwrap()
                .is_secret_shown
        })
    };
    assert!(is_masked(cx));

    click(cx, "login-toggle-secret");
    assert!(!is_masked(cx));

    click(cx, "login-toggle-secret");
    assert!(is_masked(cx));
}

#[gpui_kit::test]
fn the_login_code_needs_a_client_id(cx: &mut TestAppContext) {
    let (fixture, cx) = open_advanced(cx);

    fixture.login.update(cx, |login, cx| {
        login.start_custom_login_code(cx);
    });
    draw(cx);

    assert!(is_shown(cx, "login-error"));
    assert!(fixture
        .server
        .requests_to("POST", "device_authorization")
        .is_empty());
}

#[gpui_kit::test]
fn a_login_code_with_custom_credentials_signs_in_and_keeps_them(cx: &mut TestAppContext) {
    let (fixture, cx) = open_advanced(cx);
    script_device_login(&fixture.server);
    fill(
        &fixture,
        cx,
        [("", "typed-id"), ("", "typed-secret"), ("", ""), ("", "")],
    );

    click(cx, "login-custom-code");
    wait_until(cx, |cx| {
        fixture.login.read_with(cx, |login, _| {
            matches!(login.step, super::Step::DevicePending { .. })
        })
    });
    cx.executor().advance_clock(Duration::from_secs(5));
    wait_until(cx, |_| !fixture.signed_in.borrow().is_empty());

    assert_eq!(fixture.signed_in.borrow().as_slice(), [Some(1)]);
    let request = &fixture.server.requests_to("POST", "device_authorization")[0];
    assert_eq!(request.form("client_id"), "typed-id");
    assert_eq!(request.form("client_secret"), "typed-secret");
    let stored_settings = read_settings(cx);
    assert_eq!(
        (
            stored_settings.client_id.as_str(),
            stored_settings.client_secret.as_str()
        ),
        ("typed-id", "typed-secret")
    );
    assert_eq!(
        stored_settings.auth_tokens.unwrap().refresh_token,
        "refresh"
    );
}

#[gpui_kit::test]
fn a_rejected_client_offers_the_custom_credentials_in_the_simple_view(cx: &mut TestAppContext) {
    let (fixture, cx) = open_login(cx);
    fixture.login.update(cx, |login, cx| {
        login.view = View::Simple;
        login.fail(
            SoneError::Api {
                status: 401,
                body: String::new(),
            },
            cx,
        );
    });
    assert!(is_shown(cx, "use-custom-credentials"));
    assert!(!is_shown(cx, "dismiss-error"));

    click(cx, "use-custom-credentials");

    assert!(is_shown(cx, "login-client-id"));
    assert!(!is_shown(cx, "login-error"));
}

#[gpui_kit::test]
fn an_imported_session_signs_in_and_keeps_the_client(cx: &mut TestAppContext) {
    let (fixture, cx) = open_advanced(cx);
    click(cx, "login-method-import");
    fill(
        &fixture,
        cx,
        [
            ("", ""),
            ("", ""),
            ("", "curl 'https://auth.tidal.com/v1/oauth2/token' --data-raw 'client_id=web-id&client_secret=web-secret&refresh_token=refresh'"),
            ("", ""),
        ],
    );

    click(cx, "login-import");
    wait_until(cx, |_| !fixture.signed_in.borrow().is_empty());

    assert_eq!(fixture.signed_in.borrow().as_slice(), [Some(1)]);
    let request = &fixture.server.requests_to("POST", "/auth/token")[0];
    assert_eq!(request.form("client_id"), "web-id");
    let stored_settings = read_settings(cx);
    assert_eq!(stored_settings.client_id, "web-id");
    assert_eq!(stored_settings.auth_tokens.unwrap().access_token, "token-1");
}

#[gpui_kit::test]
fn pasted_text_without_a_client_is_explained_and_sends_nothing(cx: &mut TestAppContext) {
    let (fixture, cx) = open_advanced(cx);
    click(cx, "login-method-import");
    fill(
        &fixture,
        cx,
        [
            ("", ""),
            ("", ""),
            ("", ""),
            ("", "{\"refresh_token\":\"refresh\"}"),
        ],
    );

    click(cx, "login-import");

    assert!(is_shown(cx, "login-import-error"));
    assert!(fixture.server.requests_to("POST", "/auth/token").is_empty());
}

#[gpui_kit::test]
fn the_import_button_waits_for_pasted_text(cx: &mut TestAppContext) {
    let (_, cx) = open_advanced(cx);
    click(cx, "login-method-import");

    click(cx, "login-import");

    assert!(!is_shown(cx, "login-import-error"));
    assert!(!is_shown(cx, "login-error"));
}

#[gpui_kit::test]
fn the_help_modal_opens_and_closes(cx: &mut TestAppContext) {
    let (_, cx) = open_advanced(cx);

    click(cx, "login-help");
    assert!(is_shown(cx, "login-help-card"));

    click(cx, "login-help-close");
    assert!(!is_shown(cx, "login-help-card"));
}

#[gpui_kit::test]
fn the_mode_hint_follows_the_secret_as_it_is_typed(cx: &mut TestAppContext) {
    let (fixture, cx) = open_advanced(cx);
    assert!(!is_shown(cx, "login-hint-lossless"));

    fill(
        &fixture,
        cx,
        [("", "typed-id"), ("", ""), ("", ""), ("", "")],
    );
    assert!(is_shown(cx, "login-hint-lossless"));

    fill(
        &fixture,
        cx,
        [("", "typed-id"), ("", "typed-secret"), ("", ""), ("", "")],
    );
    assert!(is_shown(cx, "login-hint-hi-res"));
    assert!(!is_shown(cx, "login-hint-lossless"));
}

#[gpui_kit::test]
fn a_second_click_while_the_code_is_requested_sends_nothing_more(cx: &mut TestAppContext) {
    let (fixture, cx) = open_advanced(cx);
    script_device_login(&fixture.server);
    fill(
        &fixture,
        cx,
        [("", "typed-id"), ("", ""), ("", ""), ("", "")],
    );

    fixture.login.update(cx, |login, cx| {
        login.start_custom_login_code(cx);
        login.start_custom_login_code(cx);
    });
    wait_until(cx, |cx| {
        fixture.login.read_with(cx, |login, _| {
            matches!(login.step, super::Step::DevicePending { .. })
        })
    });

    assert_eq!(
        fixture
            .server
            .requests_to("POST", "device_authorization")
            .len(),
        1
    );
}

#[gpui_kit::test]
fn a_long_paste_is_masked_and_the_eye_shows_it_again(cx: &mut TestAppContext) {
    let (fixture, cx) = open_advanced(cx);
    click(cx, "login-method-import");
    let read_masks = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let inputs = fixture.login.read(cx).inputs.as_ref().unwrap();
            (inputs.is_curl_masked, inputs.is_response_masked)
        })
    };

    cx.write_to_clipboard(ClipboardItem::new_string("x".repeat(250)));
    click(cx, "login-paste-curl");
    cx.write_to_clipboard(ClipboardItem::new_string("short".into()));
    click(cx, "login-paste-response");
    assert_eq!(read_masks(cx), (true, false));

    click(cx, "login-curl-mask");
    assert_eq!(read_masks(cx), (false, false));

    click(cx, "login-response-mask");
    assert_eq!(read_masks(cx), (false, true));
}
