use gpui_kit::{AppContext, TestAppContext};
use serde_json::json;
use tidal_client::tidal_api::TidalTrack;

use super::tests::{current_id, list_ids, make_source, open_player, wait_for_save};
use super::{ContentPrefs, Player};
use crate::backend::AppState;

pub(crate) fn make_flagged_tracks(flags: &[(u64, serde_json::Value)]) -> Vec<TidalTrack> {
    flags
        .iter()
        .map(|(id, extra)| {
            let mut value = json!({ "id": id, "title": "Song", "duration": 1 });
            value
                .as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            serde_json::from_value(value).unwrap()
        })
        .collect()
}

#[gpui_kit::test]
fn the_content_preferences_are_applied_before_the_saved_queue_is_restored(cx: &mut TestAppContext) {
    let player = open_player(cx);
    player.update(cx, |player, cx| {
        player.play_queue(
            make_flagged_tracks(&[
                (1, json!({ "explicit": true })),
                (2, json!({})),
                (3, json!({ "explicit": true })),
                (4, json!({})),
            ]),
            0,
            make_source(),
            cx,
        );
        player.save_queue(cx).detach();
    });
    wait_for_save(cx);
    let prefs = ContentPrefs {
        allow_explicit: false,
        allow_ai: true,
    };
    cx.update(|cx| prefs.save(AppState::global(cx).collection.store()).unwrap());

    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let new_player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    new_player.update(cx, |player, cx| player.restore(cx));

    assert_eq!(cx.update(|cx| ContentPrefs::current(cx)), prefs);
    assert_eq!(current_id(&new_player, cx), None);
    assert_eq!(list_ids(&new_player, cx), (vec![], vec![2, 4]));
}

#[gpui_kit::test]
fn the_autoplay_mode_comes_back_after_a_restart(cx: &mut TestAppContext) {
    let player = open_player(cx);
    player.update(cx, |player, cx| player.set_autoplay(true, cx));

    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let new_player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    assert!(!new_player.read_with(cx, |player, _| player.is_autoplay_enabled()));
    new_player.update(cx, |player, cx| player.restore(cx));

    assert!(new_player.read_with(cx, |player, _| player.is_autoplay_enabled()));
}
