use super::*;

#[gpui_kit::test]
fn a_track_the_user_starts_claims_the_streaming_privileges(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    sign_in(&fixture, cx);

    play(&fixture, &[1], cx);

    wait_until(cx, |_| read_sent_types(&fixture) == [r#""USER_ACTION""#]);
}

#[gpui_kit::test]
fn resuming_claims_the_privileges_again(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    sign_in(&fixture, cx);
    play(&fixture, &[1], cx);
    fixture.player.update(cx, |player, cx| player.pause(cx));

    fixture.player.update(cx, |player, cx| player.resume(cx));

    assert_eq!(count_settled_messages(&fixture, cx), 2);
}

#[gpui_kit::test]
fn a_track_that_starts_by_itself_does_not_claim_them(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    sign_in(&fixture, cx);
    play(&fixture, &[1, 2], cx);
    let qid = fixture
        .player
        .read_with(cx, |player, _| player.model().context()[0].qid);
    let payload = format!(r#"{{"trackId":2,"qid":"{qid}"}}"#);
    fixture
        .events
        .send(AudioEvent::Pipeline {
            name: "track-advanced".into(),
            payload,
        })
        .unwrap();
    cx.run_until_parked();

    fixture.player.update(cx, |player, cx| {
        player.pause(cx);
        player.resume(cx);
    });

    assert_eq!(count_settled_messages(&fixture, cx), 2);
}

#[gpui_kit::test]
fn a_downloaded_track_claims_them_like_a_streamed_one(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    sign_in(&fixture, cx);
    play(&fixture, &[1], cx);
    wait_until(cx, |_| read_sent_types(&fixture) == [r#""USER_ACTION""#]);
    let track = make_tracks(&[1]).remove(0);

    fixture.player.update(cx, |_, cx| {
        cx.emit(PlayEvent::Started(Rc::new(PlayStart {
            track,
            source: None,
            is_local: true,
            stream_info: None,
            is_chosen_by_user: true,
        })));
        cx.emit(PlayEvent::Resumed { position_secs: 0. });
    });

    assert_eq!(count_settled_messages(&fixture, cx), 3);
}
