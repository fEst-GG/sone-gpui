use super::*;

#[tokio::test]
async fn a_user_action_is_sent_to_the_open_socket() {
    let fixture = Fixture::start().await;
    fixture.privileges.connect();
    await_within(fixture.socket.wait_for_connections(1)).await;

    fixture.privileges.notify_user_action();

    await_within(fixture.socket.wait_for_messages(1)).await;
    let sent: serde_json::Value = serde_json::from_str(&fixture.socket.messages()[0]).unwrap();
    assert_eq!(sent["type"], "USER_ACTION");
    assert!(sent["payload"]["startedAt"].as_u64().unwrap() > 1_600_000_000_000);
    assert_eq!(sent["payload"]["clientDisplayName"], "SONE");
}

#[tokio::test]
async fn a_user_action_before_the_socket_is_open_is_sent_when_it_opens() {
    let fixture = Fixture::with_backoff(Backoff::fast(), |_| {}, true, make_direct_http()).await;
    fixture.privileges.connect();
    fixture.wait_for_requests(1).await;

    fixture.privileges.notify_user_action();
    fixture.privileges.notify_user_action();
    fixture.host.gate.as_ref().unwrap().notify_one();

    await_within(fixture.socket.wait_for_messages(1)).await;
    assert_eq!(fixture.socket.messages().len(), 1);
}

#[tokio::test]
async fn another_device_taking_over_is_reported_with_its_name_and_our_own_session_is_not() {
    let mut fixture = Fixture::start().await;
    fixture.privileges.connect();
    await_within(fixture.socket.wait_for_connections(1)).await;

    fixture.socket.send(&make_takeover(OWN_SESSION, "Myself"));
    fixture
        .socket
        .send(&make_takeover("other-session", "Kitchen speaker"));
    fixture
        .socket
        .send(r#"{"type":"STREAMING_PRIVILEGES_REVOKED"}"#);

    assert_eq!(
        fixture.next_revoked().await.as_deref(),
        Some("Kitchen speaker")
    );
    assert_eq!(fixture.next_revoked().await, None);
    assert!(fixture.revoked.try_recv().is_err());
}

#[test]
fn incoming_messages_are_classified() {
    assert_eq!(parse(r#"{"type":"RECONNECT"}"#), Incoming::Reconnect);
    assert_eq!(
        parse(&make_takeover("a", "Phone")),
        Incoming::Takeover {
            session_id: Some("a".into()),
            device: Some("Phone".into()),
            started_at_ms: Some(1),
        }
    );
    assert_eq!(
        parse(r#"{"type":"STREAMING_PRIVILEGES_REVOKED"}"#),
        Incoming::Takeover {
            session_id: None,
            device: None,
            started_at_ms: None,
        }
    );
    assert_eq!(parse(r#"{"type":"PING"}"#), Incoming::Unrecognized);
    assert_eq!(parse("not json"), Incoming::Unrecognized);
}

#[test]
fn a_takeover_carries_its_start_time_only_when_it_is_a_number() {
    let cases = [
        (r#""startedAt":1700000000123"#, Some(1_700_000_000_123)),
        (r#""other":1"#, None),
        (r#""startedAt":"soon""#, None),
        (r#""startedAt":-5"#, None),
        (r#""startedAt":null"#, None),
    ];
    for (field, expected) in cases {
        let text = format!(
            r#"{{"type":"PRIVILEGED_SESSION_NOTIFICATION","payload":{{"sessionId":"a","clientDisplayName":"Phone",{field}}}}}"#
        );
        let Incoming::Takeover { started_at_ms, .. } = parse(&text) else {
            panic!("not a takeover: {text}");
        };
        assert_eq!(started_at_ms, expected, "{field}");
    }
}

#[tokio::test]
async fn a_takeover_reaches_the_host_with_its_start_time() {
    let mut fixture = Fixture::start().await;
    fixture.privileges.connect();
    await_within(fixture.socket.wait_for_connections(1)).await;

    fixture.socket.send(&make_takeover("other", "Phone"));

    assert_eq!(
        fixture.next_notice().await,
        TakeoverNotice {
            device: Some("Phone".into()),
            started_at_ms: Some(1),
            epoch: 0,
        }
    );
}

#[tokio::test]
async fn a_takeover_from_before_a_disconnect_carries_the_old_epoch() {
    let mut fixture = Fixture::start().await;
    fixture.privileges.connect();
    await_within(fixture.socket.wait_for_connections(1)).await;
    fixture.socket.send(&make_takeover("other", "Phone"));
    let notice = fixture.next_notice().await;

    fixture.privileges.disconnect();

    assert_eq!(notice.epoch, 0);
    assert_eq!(fixture.privileges.epoch(), 1);
}

#[tokio::test]
async fn a_user_action_from_before_a_sign_out_is_not_sent_after_the_next_sign_in() {
    let fixture = Fixture::with_backoff(Backoff::fast(), |_| {}, true, make_direct_http()).await;
    fixture.privileges.connect();
    fixture.wait_for_requests(1).await;
    fixture.privileges.notify_user_action();
    fixture.privileges.disconnect();
    fixture.privileges.connect();
    fixture.wait_for_requests(2).await;
    fixture.host.gate.as_ref().unwrap().notify_one();
    await_within(fixture.socket.wait_for_connections(1)).await;

    fixture.privileges.notify_tokens_refreshed();
    fixture.host.gate.as_ref().unwrap().notify_one();

    await_within(fixture.socket.wait_for_closed(1)).await;
    assert!(fixture.socket.messages().is_empty());
}

#[tokio::test]
async fn a_user_action_that_waited_too_long_is_dropped() {
    let fixture = Fixture::with_backoff(Backoff::fast(), |_| {}, true, make_direct_http()).await;
    fixture.privileges.connect();
    fixture.wait_for_requests(1).await;
    let old_timestamp_ms = message::now_ms() - 120_000;
    fixture
        .privileges
        .commands
        .send(Command::UserAction {
            started_at_ms: old_timestamp_ms,
        })
        .unwrap();
    fixture.host.gate.as_ref().unwrap().notify_one();
    await_within(fixture.socket.wait_for_connections(1)).await;

    fixture.privileges.notify_tokens_refreshed();
    fixture.host.gate.as_ref().unwrap().notify_one();

    await_within(fixture.socket.wait_for_closed(1)).await;
    assert!(fixture.socket.messages().is_empty());
}

#[tokio::test]
async fn a_user_action_while_offline_is_not_sent_when_the_network_returns() {
    let fixture = Fixture::start().await;
    fixture.privileges.connect();
    await_within(fixture.socket.wait_for_connections(1)).await;
    fixture.privileges.set_online(false);
    await_within(fixture.socket.wait_for_closed(1)).await;

    fixture.privileges.notify_user_action();
    fixture.privileges.set_online(true);
    await_within(fixture.socket.wait_for_connections(2)).await;
    fixture.privileges.notify_tokens_refreshed();

    await_within(fixture.socket.wait_for_closed(2)).await;
    assert!(fixture.socket.messages().is_empty());
}
