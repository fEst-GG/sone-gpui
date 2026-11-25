use std::sync::atomic::{AtomicBool, Ordering};

use gpui_kit::base::Root;
use gpui_kit::{AppContext, Entity, TestAppContext, VisualTestContext};
use serde_json::json;
use sone_audio::audio::AudioDevice;
use tidal_client::settings::Settings;

use super::content::ContentKind;
use super::rows::{describe_gapless_block, describe_normalize_block};
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::backend::AppState;
use crate::collection::test_support::{open_library, wait_until};
use crate::playback::content_tests::make_flagged_tracks;
use crate::playback::tests::make_source;
use crate::playback::{AudioCall, ContentPrefs, Player};
use crate::settings::{AppSettings, GaplessSupport};
use crate::settings_sheet::tests::{click, draw, press};
use crate::settings_sheet::{SettingsSheet, SheetClosed, TabId, TabView};
use crate::toast::Toaster;

pub(super) struct Fixture {
    pub(super) player: Entity<Player>,
    pub(super) settings: Entity<AppSettings>,
    pub(super) sheet: Entity<SettingsSheet>,
    pub(super) close_count: std::rc::Rc<std::cell::Cell<usize>>,
}

pub(super) type DeviceSource = fn() -> Result<Vec<AudioDevice>, String>;

pub(super) fn open(
    cx: &mut TestAppContext,
    edit: impl FnOnce(&mut Settings) + Send + 'static,
) -> (Fixture, &mut VisualTestContext) {
    open_with_devices(cx, list_two, edit)
}

pub(super) fn open_with_devices(
    cx: &mut TestAppContext,
    source: DeviceSource,
    edit: impl FnOnce(&mut Settings) + Send + 'static,
) -> (Fixture, &mut VisualTestContext) {
    open_library(cx, |_| {});
    cx.update(|cx| {
        apply_theme(DEFAULT_THEME, cx);
        AppState::global(cx).settings_file.update(edit).unwrap();
    });
    let stored = cx.update(|cx| AppState::global(cx).settings_file.load().unwrap());
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| {
        Player::new(
            events,
            stored.volume,
            stored.max_quality.clone(),
            stored.volume_normalization,
            cx,
        )
    });
    cx.update(|cx| AppSettings::init(player.clone(), cx));
    let settings = cx.update(|cx| AppSettings::global(cx));
    settings.update(cx, |settings, _| settings.use_test_devices(source));
    let sheet = cx.new(|cx| SettingsSheet::new(TabId::Playback, player.clone(), cx));
    let close_count = std::rc::Rc::new(std::cell::Cell::new(0));
    let counter = close_count.clone();
    cx.update(|cx| {
        cx.subscribe(&sheet, move |_, _: &SheetClosed, _| {
            counter.set(counter.get() + 1)
        })
        .detach();
    });
    let view = sheet.clone();
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(view, window, cx));
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(1000.)));
    draw(cx);
    (
        Fixture {
            player,
            settings,
            sheet,
            close_count,
        },
        cx,
    )
}

pub(super) fn stored(cx: &mut VisualTestContext) -> Settings {
    cx.update(|_, cx| AppState::global(cx).settings_file.load().unwrap())
}

pub(super) fn is_shown(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.debug_bounds(selector).is_some()
}

pub(super) fn toasts(cx: &mut VisualTestContext) -> Vec<String> {
    cx.update(|_, cx| Toaster::global(cx).read(cx).messages())
        .into_iter()
        .map(|(_, message)| message)
        .collect()
}

fn play_two_tracks(fixture: &Fixture, cx: &mut VisualTestContext) {
    fixture.player.update(cx, |player, cx| {
        player.play_queue(
            make_flagged_tracks(&[(1, json!({})), (2, json!({}))]),
            0,
            make_source(),
            cx,
        )
    });
}

pub(super) fn scroll_to_end(fixture: &Fixture, cx: &mut VisualTestContext) {
    fixture.sheet.update(cx, |sheet, _| {
        let max = sheet.content_scroll.max_offset();
        sheet
            .content_scroll
            .set_offset(gpui_kit::point(gpui_kit::px(0.), -max.y));
    });
    draw(cx);
}

pub(super) fn settle(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    draw(cx);
}

#[gpui_kit::test]
fn the_stored_quality_is_marked_and_a_tier_click_changes_it(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, |settings| settings.max_quality = "HIGH".into());
    assert!(is_shown(cx, "quality-high-selected"));
    assert!(!is_shown(cx, "quality-lossless-selected"));

    click(cx, "quality-lossless");
    wait_until(cx, |cx| stored(cx).max_quality == "LOSSLESS");
    settle(cx);

    assert!(is_shown(cx, "quality-lossless-selected"));
    assert!(!is_shown(cx, "quality-high-selected"));
    fixture.player.read_with(cx, |player, _| {
        assert_eq!(player.quality_ceiling(), "LOSSLESS");
    });
}

#[gpui_kit::test]
fn a_tier_answers_the_keyboard(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, |settings| settings.max_quality = "HIGH".into());
    cx.simulate_keystrokes("tab tab tab tab tab tab tab tab tab tab tab tab");

    press(cx, "enter");

    wait_until(cx, |cx| stored(cx).max_quality == "LOSSLESS");
}

#[gpui_kit::test]
fn autoplay_follows_the_player_in_both_directions(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, |_| {});
    assert!(!fixture.player.read_with(cx, |p, _| p.is_autoplay_enabled()));

    click(cx, "autoplay-switch");
    assert!(fixture.player.read_with(cx, |p, _| p.is_autoplay_enabled()));

    fixture
        .player
        .update(cx, |player, cx| player.set_autoplay(false, cx));
    settle(cx);
    click(cx, "autoplay-switch");
    assert!(fixture.player.read_with(cx, |p, _| p.is_autoplay_enabled()));
    click(cx, "autoplay-switch");
    assert!(!fixture.player.read_with(cx, |p, _| p.is_autoplay_enabled()));
}

#[gpui_kit::test]
fn a_toggle_answers_space_when_it_has_the_focus(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, |_| {});
    cx.simulate_keystrokes("tab tab tab tab tab tab tab tab tab tab tab tab tab tab");

    press(cx, "space");

    assert!(fixture.player.read_with(cx, |p, _| p.is_autoplay_enabled()));
}

#[test]
fn the_gapless_reason_names_the_cause_without_a_version() {
    assert_eq!(
        describe_gapless_block(false, false),
        Some("Not available with this GStreamer installation")
    );
    assert_eq!(
        describe_gapless_block(false, true),
        Some("Not available with this GStreamer installation")
    );
    assert_eq!(
        describe_gapless_block(true, true),
        Some("Available in normal mode only")
    );
    assert_eq!(describe_gapless_block(true, false), None);
}

#[test]
fn normalization_is_blocked_by_bit_perfect_before_a_switch() {
    assert_eq!(
        describe_normalize_block(true, true),
        Some("Disabled in bit-perfect mode")
    );
    assert_eq!(
        describe_normalize_block(false, true),
        Some("The output is switching")
    );
    assert_eq!(describe_normalize_block(false, false), None);
}

#[gpui_kit::test]
fn gapless_is_inert_without_gstreamer_support_and_works_with_it(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, |settings| settings.gapless = false);
    click(cx, "gapless-switch");
    cx.run_until_parked();
    assert!(!stored(cx).gapless);

    cx.update(|_, cx| cx.set_global(GaplessSupport(true)));
    draw(cx);
    click(cx, "gapless-switch");
    wait_until(cx, |cx| stored(cx).gapless);
    let calls = cx.update(|_, cx| AppState::global(cx).audio_commands.calls());
    assert!(calls.contains(&AudioCall::SetGapless { is_enabled: true }));
}

#[gpui_kit::test]
fn gapless_is_inert_in_exclusive_mode_even_when_supported(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, |settings| {
        settings.gapless = false;
        settings.exclusive_mode = true;
    });
    cx.update(|_, cx| cx.set_global(GaplessSupport(true)));
    draw(cx);

    click(cx, "gapless-switch");
    cx.run_until_parked();

    assert!(!stored(cx).gapless);
}

#[gpui_kit::test]
fn normalization_toggles_and_is_inert_in_bit_perfect_mode(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, |_| {});
    click(cx, "normalize-switch");
    wait_until(cx, |cx| stored(cx).volume_normalization);

    let (_, cx) = open(cx, |settings| {
        settings.bit_perfect = true;
        settings.exclusive_mode = true;
        settings.volume_normalization = false;
    });
    click(cx, "normalize-switch");
    cx.run_until_parked();
    assert!(!stored(cx).volume_normalization);
}

#[gpui_kit::test]
fn asking_before_turning_ai_off_keeps_everything_until_confirmed(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, |_| {});
    play_two_tracks(&fixture, cx);
    settle(cx);

    click(cx, "ai-switch");
    assert!(is_shown(cx, "content-off"));
    assert_eq!(
        cx.update(|_, cx| ContentPrefs::current(cx)),
        ContentPrefs::default()
    );

    click(cx, "confirm-prompt-cancel");
    assert!(!is_shown(cx, "content-off"));
    assert!(fixture.player.read_with(cx, |p, _| p.has_playback()));
    assert!(cx.update(|_, cx| ContentPrefs::current(cx)).allow_ai);
}

#[gpui_kit::test]
fn escape_dismisses_the_prompt_but_not_the_sheet(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, |_| {});
    play_two_tracks(&fixture, cx);
    settle(cx);
    click(cx, "explicit-switch");
    assert!(is_shown(cx, "content-off"));

    cx.simulate_keystrokes("escape");
    draw(cx);

    assert!(!is_shown(cx, "content-off"));
    assert!(is_shown(cx, "settings-sheet"));
    assert!(cx.update(|_, cx| ContentPrefs::current(cx)).allow_explicit);
    assert_eq!(fixture.close_count.get(), 0);

    cx.simulate_keystrokes("escape");
    assert_eq!(fixture.close_count.get(), 1);
}

#[gpui_kit::test]
fn confirming_turns_the_content_off_and_clears_the_playback(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, |_| {});
    play_two_tracks(&fixture, cx);
    settle(cx);

    click(cx, "ai-switch");
    click(cx, "confirm-prompt-confirm");

    assert_eq!(fixture.close_count.get(), 0);
    assert!(!cx.update(|_, cx| ContentPrefs::current(cx)).allow_ai);
    assert!(!fixture.player.read_with(cx, |p, _| p.has_playback()));
    assert!(!is_shown(cx, "content-off"));
}

#[gpui_kit::test]
fn the_prompt_names_the_kind_it_would_turn_off(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, |_| {});
    play_two_tracks(&fixture, cx);
    settle(cx);

    click(cx, "explicit-switch");

    assert!(is_shown(cx, "content-off"));
    let pending = fixture
        .sheet
        .read_with(cx, |sheet, cx| match &sheet.tab_view {
            TabView::Playback(tab) => tab.read(cx).pending_off,
            TabView::General(_)
            | TabView::Scrobble(_)
            | TabView::Discord(_)
            | TabView::TitleOnly => None,
        });
    assert_eq!(pending, Some(ContentKind::Explicit));
}

#[gpui_kit::test]
fn turning_content_on_needs_no_prompt_and_keeps_the_queue(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, |_| {});
    fixture
        .settings
        .update(cx, |settings, cx| settings.set_allow_ai(false, cx));
    play_two_tracks(&fixture, cx);
    settle(cx);

    click(cx, "ai-switch");

    assert!(!is_shown(cx, "content-off"));
    assert!(cx.update(|_, cx| ContentPrefs::current(cx)).allow_ai);
    assert!(fixture.player.read_with(cx, |p, _| p.has_playback()));
}

#[gpui_kit::test]
fn with_nothing_loaded_content_turns_off_at_once(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, |_| {});

    click(cx, "explicit-switch");

    assert!(!is_shown(cx, "content-off"));
    assert!(!cx.update(|_, cx| ContentPrefs::current(cx)).allow_explicit);
}

pub(super) fn make_device(id: &str) -> AudioDevice {
    AudioDevice {
        id: id.into(),
        name: format!("Device {id}"),
    }
}

pub(super) fn list_two() -> Result<Vec<AudioDevice>, String> {
    Ok(vec![make_device("hw:0"), make_device("hw:1")])
}

pub(super) fn list_none() -> Result<Vec<AudioDevice>, String> {
    Ok(Vec::new())
}

pub(super) fn fail_listing() -> Result<Vec<AudioDevice>, String> {
    Err("no ALSA".into())
}

pub(super) static IS_RELEASED: AtomicBool = AtomicBool::new(false);

pub(super) fn list_when_released() -> Result<Vec<AudioDevice>, String> {
    while !IS_RELEASED.load(Ordering::SeqCst) {
        std::thread::yield_now();
    }
    list_two()
}
