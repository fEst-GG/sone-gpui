use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use gpui_kit::base::Root;
use gpui_kit::{
    div, px, size, AppContext, Context, Entity, IntoElement, Modifiers, ParentElement, Render,
    Styled, TestAppContext, VisualTestContext, Window,
};
use sone_audio::audio::AudioDevice;
use tidal_client::settings::Settings;

use super::UserMenu;
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::artwork::ArtworkCache;
use crate::backend::AppState;
use crate::collection::test_support::{open_library, wait_until};
use crate::playback::Player;
use crate::settings::AppSettings;
use crate::toast::Toaster;

type DeviceSource = fn() -> Result<Vec<AudioDevice>, String>;

struct Harness {
    menu: Entity<UserMenu>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .justify_end()
            .child(div().p_4().child(self.menu.clone()))
    }
}

pub(super) struct Fixture {
    menu: Entity<UserMenu>,
    settings: Entity<AppSettings>,
}

pub(super) fn open(
    cx: &mut TestAppContext,
    source: DeviceSource,
    edit: impl FnOnce(&mut Settings) + Send + 'static,
) -> (Fixture, &mut VisualTestContext) {
    open_library(cx, |_| {});
    cx.update(|cx| {
        apply_theme(DEFAULT_THEME, cx);
        cx.set_global(ArtworkCache::default());
        AppState::global(cx).settings_file.update(edit).unwrap();
    });
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    cx.update(|cx| AppSettings::init(player, cx));
    let settings = cx.update(|cx| AppSettings::global(cx));
    settings.update(cx, |settings, _| settings.use_test_devices(source));
    let menu = cx.new(|_| UserMenu::new());
    let view = menu.clone();
    let (_, cx) =
        cx.add_window_view(|window, cx| Root::new(cx.new(|_| Harness { menu: view }), window, cx));
    cx.simulate_resize(size(px(600.), px(900.)));
    settle(cx);
    click(cx, "user-menu-button");
    (Fixture { menu, settings }, cx)
}

pub(super) fn settle(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

pub(super) fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).unwrap();
    cx.simulate_click(bounds.center(), Modifiers::default());
    settle(cx);
}

pub(super) fn is_shown(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.debug_bounds(selector).is_some()
}

pub(super) fn read_stored(cx: &mut VisualTestContext) -> Settings {
    cx.update(|_, cx| AppState::global(cx).settings_file.load().unwrap())
}

pub(super) fn read_toasts(cx: &mut VisualTestContext) -> Vec<String> {
    cx.update(|_, cx| Toaster::global(cx).read(cx).messages())
        .into_iter()
        .map(|(_, message)| message)
        .collect()
}

fn make_device(id: &str) -> AudioDevice {
    AudioDevice {
        id: id.into(),
        name: format!("Device {id}"),
    }
}

pub(super) fn list_two_devices() -> Result<Vec<AudioDevice>, String> {
    Ok(vec![make_device("hw:0"), make_device("hw:1")])
}

fn list_no_devices() -> Result<Vec<AudioDevice>, String> {
    Ok(Vec::new())
}

fn fail_device_listing() -> Result<Vec<AudioDevice>, String> {
    Err("no ALSA".into())
}

static IS_RELEASED: AtomicBool = AtomicBool::new(false);

fn list_devices_when_released() -> Result<Vec<AudioDevice>, String> {
    while !IS_RELEASED.load(Ordering::SeqCst) {
        std::thread::yield_now();
    }
    list_two_devices()
}

#[gpui_kit::test]
fn the_menu_shows_bit_perfect_and_devices_only_in_exclusive_mode(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, list_two_devices, |_| {});
    assert!(is_shown(cx, "user-menu-exclusive"));
    assert!(!is_shown(cx, "user-menu-bit-perfect"));
    assert!(!is_shown(cx, "device-select"));

    click(cx, "user-menu-exclusive");
    wait_until(cx, |cx| read_stored(cx).exclusive_mode);
    wait_until(cx, |cx| {
        settle(cx);
        is_shown(cx, "device-select")
    });

    assert!(is_shown(cx, "user-menu-bit-perfect"));
    assert!(fixture.menu.read_with(cx, |menu, _| menu.is_open));
    assert_eq!(
        read_toasts(cx),
        ["Exclusive output on — takes effect next track"]
    );
}

#[gpui_kit::test]
fn choosing_a_device_stores_it_and_keeps_the_menu_open(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, list_two_devices, |settings| {
        settings.exclusive_mode = true;
        settings.exclusive_device = Some("hw:0".into());
    });
    wait_until(cx, |cx| {
        settle(cx);
        is_shown(cx, "device-select")
    });

    click(cx, "device-select");
    click(cx, "device-select-option-1");

    wait_until(cx, |cx| {
        read_stored(cx).exclusive_device.as_deref() == Some("hw:1")
    });
    assert!(!is_shown(cx, "device-select-list"));
    assert!(fixture.menu.read_with(cx, |menu, _| menu.is_open));
}

#[gpui_kit::test]
fn the_device_row_stays_hidden_while_loading_and_when_nothing_is_listed(cx: &mut TestAppContext) {
    IS_RELEASED.store(false, Ordering::SeqCst);
    let (_, cx) = open(cx, list_devices_when_released, |settings| {
        settings.exclusive_mode = true
    });
    assert!(is_shown(cx, "user-menu-bit-perfect"));
    assert!(!is_shown(cx, "device-select"));
    IS_RELEASED.store(true, Ordering::SeqCst);
    wait_until(cx, |cx| {
        settle(cx);
        is_shown(cx, "device-select")
    });
}

#[gpui_kit::test]
fn an_empty_device_listing_shows_no_device_row(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, list_no_devices, |settings| {
        settings.exclusive_mode = true
    });
    settle(cx);
    assert!(is_shown(cx, "user-menu-bit-perfect"));
    assert!(!is_shown(cx, "device-select"));
}

#[gpui_kit::test]
fn a_failed_device_listing_shows_no_device_row(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, fail_device_listing, |settings| {
        settings.exclusive_mode = true
    });
    settle(cx);
    assert!(is_shown(cx, "user-menu-bit-perfect"));
    assert!(!is_shown(cx, "device-select"));
}

#[gpui_kit::test]
fn bit_perfect_switches_on_and_announces_it(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, list_two_devices, |settings| {
        settings.exclusive_mode = true
    });
    wait_until(cx, |cx| {
        settle(cx);
        is_shown(cx, "device-select")
    });

    click(cx, "user-menu-bit-perfect");
    wait_until(cx, |cx| {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(30));
        settle(cx);
        read_stored(cx).bit_perfect
    });

    assert!(read_stored(cx).exclusive_mode);
    assert_eq!(
        read_toasts(cx),
        ["Bit-perfect on — takes effect next track"]
    );
}

#[gpui_kit::test]
fn turning_exclusive_off_and_on_lists_the_devices_again_after_a_failure(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, fail_device_listing, |settings| {
        settings.exclusive_mode = true
    });
    settle(cx);
    assert!(!is_shown(cx, "device-select"));
    fixture.settings.update(cx, |settings, _| {
        settings.use_test_devices(list_two_devices)
    });

    click(cx, "user-menu-exclusive");
    wait_until(cx, |cx| {
        fixture
            .settings
            .read_with(cx, |settings, _| !settings.get().exclusive_mode)
    });
    settle(cx);
    click(cx, "user-menu-exclusive");

    wait_until(cx, |cx| {
        settle(cx);
        is_shown(cx, "device-select")
    });
}

#[gpui_kit::test]
fn a_toggle_row_does_nothing_while_the_output_is_switching(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, list_two_devices, |_| {});
    fixture
        .settings
        .update(cx, |settings, _| settings.mark_output_switching(true));
    settle(cx);

    click(cx, "user-menu-exclusive");

    assert!(!read_stored(cx).exclusive_mode);
    assert!(read_toasts(cx).is_empty());
}

static PLUGGED_COUNT: AtomicUsize = AtomicUsize::new(1);

fn list_plugged_devices() -> Result<Vec<AudioDevice>, String> {
    Ok((0..PLUGGED_COUNT.load(Ordering::SeqCst))
        .map(|index| make_device(&format!("hw:{index}")))
        .collect())
}

#[gpui_kit::test]
fn a_device_plugged_in_while_the_menu_is_closed_shows_after_reopening(cx: &mut TestAppContext) {
    let (_fixture, cx) = open(cx, list_plugged_devices, |settings| {
        settings.exclusive_mode = true;
        settings.exclusive_device = Some("hw:0".into());
    });
    wait_until(cx, |cx| {
        settle(cx);
        is_shown(cx, "device-select")
    });
    click(cx, "device-select");
    assert!(!is_shown(cx, "device-select-option-1"));
    click(cx, "device-select");

    click(cx, "user-menu-button");
    PLUGGED_COUNT.store(2, Ordering::SeqCst);
    click(cx, "user-menu-button");

    wait_until(cx, |cx| {
        settle(cx);
        is_shown(cx, "device-select")
    });
    click(cx, "device-select");
    wait_until(cx, |cx| {
        settle(cx);
        is_shown(cx, "device-select-option-1")
    });
}
