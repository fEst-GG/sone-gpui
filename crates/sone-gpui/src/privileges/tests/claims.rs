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
fn a_downloaded_track_never_claims_them(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    sign_in(&fixture, cx);
    let track = make_tracks(&[1]).remove(0);
    let local_start = |is_chosen_by_user| {
        PlayEvent::Started(Rc::new(PlayStart {
            track: track.clone(),
            source: None,
            is_local: true,
            stream_info: None,
            is_chosen_by_user,
        }))
    };

    fixture.player.update(cx, |_, cx| {
        cx.emit(local_start(true));
        cx.emit(PlayEvent::Resumed { position_secs: 0. });
    });
    play(&fixture, &[2], cx);

    assert_eq!(count_settled_messages(&fixture, cx), 1);
}
