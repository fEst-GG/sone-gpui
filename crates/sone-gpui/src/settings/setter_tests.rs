use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::{AppContext, Entity, TestAppContext, VisualTestContext};

use super::{AppSettings, SettingsChanged};
use crate::backend::AppState;
use crate::collection::test_support::{open_library, wait_until};
use crate::playback::Player;

struct Fixture {
    player: Entity<Player>,
    settings: Entity<AppSettings>,
    events: Rc<RefCell<Vec<Vec<String>>>>,
}

fn open(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    open_library(cx, |_| {});
    let (_, audio_events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(audio_events, 1., "HI_RES_LOSSLESS".into(), false, cx));
    cx.update(|cx| AppSettings::init(player.clone(), cx));
    let settings = cx.update(|cx| AppSettings::global(cx));
    let events = Rc::new(RefCell::new(Vec::new()));
    let recorded = events.clone();
    cx.update(|cx| {
        cx.subscribe(&settings, move |_, event: &SettingsChanged, _| {
            recorded.borrow_mut().push(event.keys.clone());
        })
        .detach()
    });
    let fixture = Fixture {
        player,
        settings,
        events,
    };
    (fixture, cx.add_empty_window())
}

fn read_stored(cx: &mut VisualTestContext) -> tidal_client::settings::Settings {
    cx.update(|_, cx| AppState::global(cx).settings_file.load().unwrap())
}

#[gpui_kit::test]
fn the_max_quality_reaches_the_player_the_downloads_and_the_file(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);

    fixture
        .settings
        .update(cx, |settings, cx| settings.set_max_quality("LOSSLESS", cx))
        .unwrap();

    wait_until(cx, |cx| read_stored(cx).max_quality == "LOSSLESS");
    wait_until(cx, |cx| {
        fixture
            .player
            .read_with(cx, |player, _| player.quality_ceiling() == "LOSSLESS")
    });
    assert_eq!(
        fixture
            .player
            .read_with(cx, |player, _| player.quality_ceiling().to_string()),
        "LOSSLESS"
    );
    assert_eq!(
        cx.update(|_, cx| AppState::global(cx).offline.quality_ceiling()),
        "LOSSLESS"
    );
    wait_until(cx, |_| fixture.events.borrow().len() == 1);
    assert_eq!(fixture.events.borrow()[0], ["max_quality"]);
    assert_eq!(
        fixture
            .settings
            .read_with(cx, |settings, _| settings.get().max_quality.clone()),
        "LOSSLESS"
    );
}

#[gpui_kit::test]
fn an_unknown_max_quality_changes_nothing(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);

    let result = fixture
        .settings
        .update(cx, |settings, cx| settings.set_max_quality("MASTER", cx));

    assert!(result.is_err());
    assert_eq!(
        fixture
            .player
            .read_with(cx, |player, _| player.quality_ceiling().to_string()),
        "HI_RES_LOSSLESS"
    );
    assert!(!cx.update(|_, cx| AppState::global(cx).settings_file.path().exists()));
}

#[gpui_kit::test]
fn a_change_written_elsewhere_reaches_the_settings_and_its_listeners(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);

    cx.update(|_, cx| {
        AppState::global(cx)
            .settings_file
            .update(|settings| settings.last_track_id = Some(5))
            .unwrap();
    });

    wait_until(cx, |_| fixture.events.borrow().len() == 1);
    assert_eq!(
        fixture
            .settings
            .read_with(cx, |settings, _| settings.get().last_track_id),
        Some(5)
    );
}

#[gpui_kit::test]
fn a_quality_that_could_not_be_saved_is_not_applied(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    let path = cx.update(|_, cx| AppState::global(cx).settings_file.path().to_path_buf());
    std::fs::write(&path, b"SONE\x01 foreign").unwrap();

    fixture
        .settings
        .update(cx, |settings, cx| settings.set_max_quality("HIGH", cx))
        .unwrap();

    wait_until(cx, |cx| {
        cx.update(|_, cx| {
            crate::toast::Toaster::global(cx)
                .read(cx)
                .messages()
                .iter()
                .any(|(_, message)| message == "Settings were not saved")
        })
    });
    assert_eq!(
        fixture
            .player
            .read_with(cx, |player, _| player.quality_ceiling().to_string()),
        "HI_RES_LOSSLESS"
    );
    assert_eq!(
        cx.update(|_, cx| AppState::global(cx).offline.quality_ceiling()),
        "HI_RES_LOSSLESS"
    );
}

#[gpui_kit::test]
fn quick_changes_land_in_the_order_they_were_made(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);

    fixture.settings.update(cx, |settings, cx| {
        for quality in ["LOSSLESS", "HIGH", "LOSSLESS", "HIGH"] {
            settings.set_max_quality(quality, cx).unwrap();
        }
    });

    wait_until(cx, |_| fixture.events.borrow().len() == 4);
    wait_until(cx, |cx| {
        fixture
            .player
            .read_with(cx, |player, _| player.quality_ceiling() == "HIGH")
    });
    assert_eq!(read_stored(cx).max_quality, "HIGH");
    assert_eq!(
        fixture
            .player
            .read_with(cx, |player, _| player.quality_ceiling().to_string()),
        "HIGH"
    );
    assert_eq!(
        cx.update(|_, cx| AppState::global(cx).offline.quality_ceiling()),
        "HIGH"
    );
}
