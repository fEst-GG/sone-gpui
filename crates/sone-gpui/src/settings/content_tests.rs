use gpui_kit::{TestAppContext, VisualTestContext};
use serde_json::json;

use super::setter_tests::open;
use crate::backend::AppState;
use crate::playback::content_tests::make_flagged_tracks;
use crate::playback::tests::make_source;
use crate::playback::ContentPrefs;
use crate::toast::{ToastKind, Toaster};

fn stored_prefs(cx: &mut VisualTestContext) -> ContentPrefs {
    cx.update(|_, cx| ContentPrefs::load(AppState::global(cx).collection.store()))
}

fn list_toasts(cx: &mut VisualTestContext) -> Vec<(ToastKind, String)> {
    cx.update(|_, cx| Toaster::global(cx).read(cx).messages())
}

#[gpui_kit::test]
fn turning_explicit_content_off_is_saved_applied_and_clears_the_playback(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.player.update(cx, |player, cx| {
        player.play_queue(
            make_flagged_tracks(&[(1, json!({})), (2, json!({ "explicit": true }))]),
            0,
            make_source(),
            cx,
        )
    });

    fixture
        .settings
        .update(cx, |settings, cx| settings.set_allow_explicit(false, cx));

    let expected = ContentPrefs {
        allow_explicit: false,
        allow_ai: true,
    };
    assert_eq!(stored_prefs(cx), expected);
    assert_eq!(cx.update(|_, cx| ContentPrefs::current(cx)), expected);
    fixture.player.read_with(cx, |player, _| {
        assert_eq!(player.content_prefs(), expected);
        assert!(player.current_track().is_none());
        assert_eq!(player.queue_len(), 0);
        assert!(!player.is_playing());
    });
    assert_eq!(fixture.events.borrow().as_slice(), [["allow_explicit"]]);
}

#[gpui_kit::test]
fn turning_content_back_on_keeps_the_queue(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture
        .settings
        .update(cx, |settings, cx| settings.set_allow_ai(false, cx));
    fixture.player.update(cx, |player, cx| {
        player.play_queue(
            make_flagged_tracks(&[(1, json!({})), (2, json!({}))]),
            0,
            make_source(),
            cx,
        )
    });

    fixture
        .settings
        .update(cx, |settings, cx| settings.set_allow_ai(true, cx));
    fixture
        .settings
        .update(cx, |settings, cx| settings.set_allow_ai(true, cx));

    assert_eq!(stored_prefs(cx), ContentPrefs::default());
    fixture.player.read_with(cx, |player, _| {
        assert_eq!(player.current_track().map(|track| track.id), Some(1));
        assert_eq!(player.queue_len(), 2);
    });
    assert_eq!(
        fixture.events.borrow().as_slice(),
        [["allow_ai"], ["allow_ai"]]
    );
}

#[gpui_kit::test]
fn a_blocked_track_is_refused_with_the_reason(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture
        .settings
        .update(cx, |settings, cx| settings.set_allow_explicit(false, cx));

    fixture.player.update(cx, |player, cx| {
        player.play_queue(
            make_flagged_tracks(&[(1, json!({})), (2, json!({ "explicit": true }))]),
            1,
            make_source(),
            cx,
        )
    });

    fixture
        .player
        .read_with(cx, |player, _| assert!(player.current_track().is_none()));
    assert_eq!(
        list_toasts(cx),
        [(
            ToastKind::Info,
            "Explicit content is turned off in Settings".to_string()
        )]
    );
}

#[gpui_kit::test]
fn playing_only_blocked_tracks_says_which_setting_blocks_them(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture
        .settings
        .update(cx, |settings, cx| settings.set_allow_ai(false, cx));

    fixture.player.update(cx, |player, cx| {
        player.play_all(
            make_flagged_tracks(&[(1, json!({ "ai": true }))]),
            make_source(),
            false,
            cx,
        )
    });

    assert_eq!(
        list_toasts(cx),
        [(
            ToastKind::Info,
            "AI content is turned off in Settings".to_string()
        )]
    );
}
