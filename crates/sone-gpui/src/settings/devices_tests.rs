use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use gpui_kit::{TestAppContext, VisualTestContext};
use sone_audio::audio::AudioDevice;

use super::setter_tests::{advance_until, open, open_with, read_stored, Fixture};
use crate::backend::AppState;
use crate::collection::test_support::wait_until;
use crate::playback::AudioCall;

static LISTINGS: AtomicUsize = AtomicUsize::new(0);

fn make_device(id: &str) -> AudioDevice {
    AudioDevice {
        id: id.into(),
        name: format!("Device {id}"),
    }
}

fn list_two() -> Result<Vec<AudioDevice>, String> {
    Ok(vec![make_device("hw:0"), make_device("hw:1")])
}

fn count_and_list_two() -> Result<Vec<AudioDevice>, String> {
    LISTINGS.fetch_add(1, Ordering::SeqCst);
    list_two()
}

fn list_none() -> Result<Vec<AudioDevice>, String> {
    Ok(Vec::new())
}

fn fail_listing() -> Result<Vec<AudioDevice>, String> {
    Err("no ALSA".into())
}

fn use_devices(
    fixture: &Fixture,
    source: fn() -> Result<Vec<AudioDevice>, String>,
    cx: &mut VisualTestContext,
) {
    fixture
        .settings
        .update(cx, |settings, _| settings.use_test_devices(source));
}

fn run_listing(fixture: &Fixture, cx: &mut VisualTestContext) -> Result<Vec<AudioDevice>, String> {
    let task = fixture
        .settings
        .update(cx, |settings, cx| settings.list_output_devices(cx));
    let outcome = std::rc::Rc::new(std::cell::RefCell::new(None));
    let slot = outcome.clone();
    cx.update(|_, cx| {
        cx.spawn(async move |_| *slot.borrow_mut() = Some(task.await))
            .detach()
    });
    wait_until(cx, |_| outcome.borrow().is_some());
    let result = outcome.borrow_mut().take().unwrap();
    result
}

fn exclusive_calls(cx: &mut VisualTestContext) -> Vec<AudioCall> {
    let calls = cx.update(|_, cx| AppState::global(cx).audio_commands.calls());
    calls
        .into_iter()
        .filter(|call| matches!(call, AudioCall::SetExclusive { .. }))
        .collect()
}

#[gpui_kit::test]
fn the_devices_are_served_from_the_cache_until_forgotten(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    use_devices(&fixture, count_and_list_two, cx);

    let first = run_listing(&fixture, cx).unwrap();
    let second = run_listing(&fixture, cx).unwrap();

    let ids: Vec<&str> = first.iter().map(|device| device.id.as_str()).collect();
    assert_eq!(ids, ["hw:0", "hw:1"]);
    assert_eq!(second.len(), 2);
    assert_eq!(LISTINGS.load(Ordering::SeqCst), 1);
}

#[gpui_kit::test]
fn exclusive_mode_without_a_device_picks_the_first_one(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    use_devices(&fixture, list_two, cx);

    fixture
        .settings
        .update(cx, |settings, cx| settings.set_exclusive_mode(true, cx));

    wait_until(cx, |cx| {
        read_stored(cx).exclusive_device.as_deref() == Some("hw:0")
    });
    wait_until(cx, |cx| {
        exclusive_calls(cx).contains(&AudioCall::SetExclusive {
            is_enabled: true,
            device: Some("hw:0".into()),
        })
    });
}

#[gpui_kit::test]
fn a_device_that_was_chosen_is_kept(cx: &mut TestAppContext) {
    let (fixture, cx) = open_with(cx, |settings| {
        settings.exclusive_device = Some("hw:1".into())
    });
    use_devices(&fixture, list_two, cx);

    fixture
        .settings
        .update(cx, |settings, cx| settings.set_exclusive_mode(true, cx));
    wait_until(cx, |cx| read_stored(cx).exclusive_mode);
    cx.executor().advance_clock(Duration::from_millis(50));
    cx.run_until_parked();

    assert_eq!(read_stored(cx).exclusive_device.as_deref(), Some("hw:1"));
}

#[gpui_kit::test]
fn bit_perfect_without_a_device_picks_the_first_one(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    use_devices(&fixture, list_two, cx);

    fixture
        .settings
        .update(cx, |settings, cx| settings.set_bit_perfect(true, cx));
    advance_until(cx, |cx| read_stored(cx).exclusive_device.is_some());

    assert_eq!(read_stored(cx).exclusive_device.as_deref(), Some("hw:0"));
}

#[gpui_kit::test]
fn no_device_or_a_failed_listing_selects_nothing(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);

    use_devices(&fixture, list_none, cx);
    fixture
        .settings
        .update(cx, |settings, cx| settings.set_exclusive_mode(true, cx));
    wait_until(cx, |cx| read_stored(cx).exclusive_mode);
    cx.run_until_parked();
    assert_eq!(read_stored(cx).exclusive_device, None);
    assert!(run_listing(&fixture, cx).unwrap().is_empty());

    use_devices(&fixture, fail_listing, cx);
    assert_eq!(run_listing(&fixture, cx).err(), Some("no ALSA".to_string()));
}

static DEVICE_COUNT: AtomicUsize = AtomicUsize::new(1);

fn list_counted_devices() -> Result<Vec<AudioDevice>, String> {
    Ok((0..DEVICE_COUNT.load(Ordering::SeqCst))
        .map(|index| make_device(&format!("hw:{index}")))
        .collect())
}

#[gpui_kit::test]
fn a_device_added_after_forgetting_the_list_is_listed(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    use_devices(&fixture, list_counted_devices, cx);
    assert_eq!(run_listing(&fixture, cx).unwrap().len(), 1);

    DEVICE_COUNT.store(2, Ordering::SeqCst);
    assert_eq!(run_listing(&fixture, cx).unwrap().len(), 1);
    fixture
        .settings
        .update(cx, |settings, _| settings.forget_output_devices());

    assert_eq!(run_listing(&fixture, cx).unwrap().len(), 2);
}
