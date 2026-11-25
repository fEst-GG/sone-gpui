use gpui_kit::{Keystroke, Modifiers, TestAppContext};
use serde_json::json;

use super::keystroke::combo_from_keystroke;
use super::{ActionId, BindingError, Bindings, KeyCombo, Shortcuts, STORAGE_KEY};
use crate::backend::AppState;
use crate::collection::test_support::open_library;

fn stroke(key: &str, key_char: Option<&str>, modifiers: Modifiers) -> Keystroke {
    Keystroke {
        modifiers,
        key: key.into(),
        key_char: key_char.map(Into::into),
    }
}

fn ctrl() -> Modifiers {
    Modifiers {
        control: true,
        ..Modifiers::default()
    }
}

#[test]
fn the_physical_key_decides_whatever_the_layout() {
    let plain = Modifiers::default();
    let cases = [
        (stroke("m", Some("ь"), plain), KeyCombo::plain("KeyM")),
        (stroke("ь", None, plain), KeyCombo::plain("KeyM")),
        (stroke("Ь", None, plain), KeyCombo::plain("KeyM")),
        (
            stroke("k", Some("л"), ctrl()),
            KeyCombo::with("KeyK", true, false, false),
        ),
        (stroke("space", Some(" "), plain), KeyCombo::plain("Space")),
        (
            stroke("?", Some("?"), plain),
            KeyCombo::with("Slash", false, true, false),
        ),
        (
            stroke("right", None, ctrl()),
            KeyCombo::with("ArrowRight", true, false, false),
        ),
        (
            stroke(
                "r",
                None,
                Modifiers {
                    control: true,
                    shift: true,
                    ..plain
                },
            ),
            KeyCombo::with("KeyR", true, true, false),
        ),
        (
            stroke("left", None, Modifiers { alt: true, ..plain }),
            KeyCombo::with("ArrowLeft", false, false, true),
        ),
        (
            stroke("0", Some("0"), ctrl()),
            KeyCombo::with("Digit0", true, false, false),
        ),
        (
            stroke("=", None, ctrl()),
            KeyCombo::with("Equal", true, false, false),
        ),
    ];
    for (keystroke, expected) in cases {
        assert_eq!(
            combo_from_keystroke(&keystroke),
            Some(expected),
            "{keystroke:?}"
        );
    }
}

#[test]
fn the_default_bindings_serialize_to_the_react_storage_format() {
    let json = Bindings::default().to_json();

    assert_eq!(
        json["playPause"],
        json!({"code": "Space", "mod": false, "shift": false, "alt": false})
    );
    assert_eq!(json["nextTrack"]["code"], "ArrowRight");
    assert_eq!(json["nextTrack"]["mod"], true);
    assert_eq!(json["muteToggle"]["code"], "KeyM");
    assert!(json.get("refreshData").is_none());
    assert_eq!(Bindings::from_json(Some(&json)), Bindings::default());
}

#[test]
fn invalid_or_missing_entries_fall_back_to_the_defaults() {
    let stored = json!({
        "playPause": {"code": "KeyP", "mod": false, "shift": false, "alt": false},
        "nextTrack": "garbage",
        "prevTrack": {"code": 5},
        "volumeUp": null,
        "toggleShuffle": {"code": "Escape", "mod": false, "shift": false, "alt": false},
    });

    let bindings = Bindings::from_json(Some(&stored));

    assert_eq!(
        bindings.get(ActionId::PlayPause),
        Some(&KeyCombo::plain("KeyP"))
    );
    assert_eq!(bindings.get(ActionId::VolumeUp), None);
    for action in [
        ActionId::NextTrack,
        ActionId::PreviousTrack,
        ActionId::ToggleShuffle,
    ] {
        assert_eq!(
            bindings.get(action),
            Some(&action.meta().default),
            "{action:?}"
        );
    }
    assert_eq!(Bindings::from_json(Some(&json!(7))), Bindings::default());
    assert_eq!(Bindings::from_json(None), Bindings::default());
}

#[test]
fn a_default_taken_by_another_action_leaves_the_missing_entry_unbound() {
    let stored = json!({
        "muteToggle": null,
        "likeToggle": {"code": "KeyM", "mod": false, "shift": false, "alt": false},
    });

    let bindings = Bindings::from_json(Some(&stored));

    assert_eq!(
        bindings.get(ActionId::ToggleLike),
        Some(&KeyCombo::plain("KeyM"))
    );
    assert_eq!(bindings.get(ActionId::ToggleMute), None);
}

#[test]
fn setting_a_binding_rejects_fixed_reserved_and_taken_combos() {
    let mut bindings = Bindings::default();

    assert_eq!(
        bindings.set(ActionId::NavigateBack, None),
        Err(BindingError::Fixed)
    );
    assert_eq!(
        bindings.set(ActionId::PlayPause, Some(KeyCombo::plain("Escape"))),
        Err(BindingError::Reserved)
    );
    assert_eq!(
        bindings.set(ActionId::PlayPause, Some(KeyCombo::plain("KeyM"))),
        Err(BindingError::Taken(ActionId::ToggleMute))
    );
    assert_eq!(
        bindings.set(ActionId::PlayPause, Some(KeyCombo::plain("KeyP"))),
        Ok(())
    );
    assert_eq!(bindings.reset(ActionId::PlayPause), Ok(()));
    assert_eq!(
        bindings.get(ActionId::PlayPause),
        Some(&KeyCombo::plain("Space"))
    );
}

#[gpui_kit::test]
fn a_changed_binding_is_stored_and_read_back_by_a_new_session(cx: &mut TestAppContext) {
    open_library(cx, |_| {});
    let shortcuts = cx.update(Shortcuts::global);

    shortcuts.update(cx, |shortcuts, cx| {
        shortcuts
            .set_binding(ActionId::ToggleMute, Some(KeyCombo::plain("KeyN")), cx)
            .unwrap();
    });

    let stored = cx.update(|cx| {
        AppState::global(cx)
            .collection
            .store()
            .preference(STORAGE_KEY)
            .unwrap()
    });
    assert_eq!(stored.as_ref().unwrap()["muteToggle"]["code"], "KeyN");
    assert_eq!(
        Bindings::from_json(stored.as_ref()).get(ActionId::ToggleMute),
        Some(&KeyCombo::plain("KeyN"))
    );
}
