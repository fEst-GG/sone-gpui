use super::super::Step;
use super::*;

fn script_device_authorization(server: &FakeTidal, device_code: &str, expires_in: u64) {
    server.fail_next(
        "POST",
        "device_authorization",
        Fault::Status(
            200,
            json!({
                "deviceCode": device_code,
                "userCode": "ABC123",
                "verificationUri": "link.tidal.com",
                "expiresIn": expires_in,
                "interval": 5,
            })
            .to_string(),
        ),
    );
}

fn script_token_error(server: &FakeTidal, error: &str) {
    server.fail_next(
        "POST",
        "/auth/token",
        Fault::Status(400, json!({ "error": error }).to_string()),
    );
}

fn script_token_success(server: &FakeTidal) {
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

fn poll_count(fixture: &Fixture) -> usize {
    fixture.server.requests_to("POST", "/auth/token").len()
}

fn wait_for_polls(fixture: &Fixture, cx: &mut VisualTestContext, count: usize) {
    wait_until(cx, |_| poll_count(fixture) == count);
    settle(cx);
}

fn settle(cx: &mut VisualTestContext) {
    std::thread::sleep(Duration::from_millis(100));
    cx.run_until_parked();
}

fn wait_for_code(fixture: &Fixture, cx: &mut VisualTestContext) {
    wait_until(cx, |cx| {
        fixture.login.read_with(cx, |login, _| {
            matches!(login.step, Step::DevicePending { .. })
        })
    });
}

fn request_code(fixture: &Fixture, cx: &mut VisualTestContext) {
    click(cx, "login-tab-code");
    click(cx, "get-login-code");
    wait_for_code(fixture, cx);
}

fn advance(cx: &mut VisualTestContext, seconds: u64) {
    cx.executor().advance_clock(Duration::from_secs(seconds));
    settle(cx);
}

#[gpui_kit::test]
fn slow_down_adds_five_seconds_to_the_polling_interval(cx: &mut TestAppContext) {
    let (fixture, cx) = open_login(cx);
    script_device_authorization(&fixture.server, "device", 300);
    script_token_error(&fixture.server, "slow_down");
    script_token_success(&fixture.server);
    request_code(&fixture, cx);

    advance(cx, 5);
    wait_for_polls(&fixture, cx, 1);
    advance(cx, 5);
    assert_eq!(poll_count(&fixture), 1);
    assert!(fixture.signed_in.borrow().is_empty());

    advance(cx, 5);
    wait_until(cx, |_| !fixture.signed_in.borrow().is_empty());
    assert_eq!(poll_count(&fixture), 2);
}

#[gpui_kit::test]
fn an_expired_code_stops_polling_and_offers_a_new_one(cx: &mut TestAppContext) {
    let (fixture, cx) = open_login(cx);
    script_device_authorization(&fixture.server, "device", 12);
    script_token_error(&fixture.server, "authorization_pending");
    script_token_error(&fixture.server, "authorization_pending");
    request_code(&fixture, cx);

    advance(cx, 5);
    wait_for_polls(&fixture, cx, 1);
    advance(cx, 5);
    wait_for_polls(&fixture, cx, 2);
    assert!(!is_shown(cx, "login-code-expired"));

    advance(cx, 5);
    assert!(is_shown(cx, "login-code-expired"));
    assert!(is_shown(cx, "get-new-code"));
    advance(cx, 60);
    assert_eq!(poll_count(&fixture), 2);
}

#[gpui_kit::test]
fn a_new_code_after_expiry_signs_in(cx: &mut TestAppContext) {
    let (fixture, cx) = open_login(cx);
    script_device_authorization(&fixture.server, "device", 4);
    request_code(&fixture, cx);
    advance(cx, 5);
    assert!(is_shown(cx, "get-new-code"));

    script_device_authorization(&fixture.server, "device-2", 300);
    script_token_success(&fixture.server);
    click(cx, "get-new-code");
    wait_for_code(&fixture, cx);
    advance(cx, 5);
    wait_until(cx, |_| !fixture.signed_in.borrow().is_empty());

    assert_eq!(
        fixture
            .server
            .requests_to("POST", "device_authorization")
            .len(),
        2
    );
    let polls = fixture.server.requests_to("POST", "/auth/token");
    assert_eq!(polls.len(), 1);
    assert_eq!(polls[0].form("device_code"), "device-2");
}
