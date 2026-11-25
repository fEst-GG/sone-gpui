use super::*;

#[gpui_kit::test]
fn another_device_taking_over_pauses_playback_and_names_the_device(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    sign_in(&fixture, cx);
    play(&fixture, &[1], cx);

    fixture
        .server
        .socket()
        .send(&make_notification("own-session", "This very app"));
    fixture
        .server
        .socket()
        .send(&make_notification("other-session", "Kitchen speaker"));

    wait_until(cx, |cx| {
        !fixture
            .player
            .read_with(cx, |player, _| player.is_playing())
    });
    assert_eq!(
        read_toasts(cx),
        [(
            ToastKind::Info,
            "Playback paused: Kitchen speaker started playing".to_string()
        )]
    );
}

#[gpui_kit::test]
fn a_takeover_without_a_name_says_another_device(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    sign_in(&fixture, cx);
    play(&fixture, &[1], cx);

    fixture
        .server
        .socket()
        .send(r#"{"type":"STREAMING_PRIVILEGES_REVOKED"}"#);

    wait_until(cx, |cx| {
        !fixture
            .player
            .read_with(cx, |player, _| player.is_playing())
    });
    assert_eq!(
        read_toasts(cx)[0].1,
        "Playback paused: another device started playing"
    );
}

#[gpui_kit::test]
fn a_takeover_while_paused_or_playing_a_download_changes_nothing(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    sign_in(&fixture, cx);
    play(&fixture, &[1], cx);
    fixture.player.update(cx, |player, cx| player.pause(cx));
    fixture
        .server
        .socket()
        .send(&make_notification("other-session", "Kitchen speaker"));
    fixture.server.socket().send(r#"{"type":"RECONNECT"}"#);
    wait_until(cx, |_| fixture.server.socket().connection_count() == 2);
    assert!(read_toasts(cx).is_empty());

    let track = make_tracks(&[1]).remove(0);
    fixture.player.update(cx, |player, cx| {
        cx.emit(PlayEvent::Started(Rc::new(PlayStart {
            track,
            source: None,
            is_local: true,
            stream_info: None,
            is_chosen_by_user: true,
        })));
        player.resume(cx);
    });
    fixture
        .server
        .socket()
        .send(&make_notification("other-session", "Kitchen speaker"));
    fixture.server.socket().send(r#"{"type":"RECONNECT"}"#);
    wait_until(cx, |_| fixture.server.socket().connection_count() == 3);

    assert!(read_toasts(cx).is_empty());
    assert!(fixture
        .player
        .read_with(cx, |player, _| player.is_playing()));
}
