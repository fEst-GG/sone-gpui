use gpui_kit::{App, TestAppContext};
use tokio::sync::mpsc::unbounded_channel;

use super::setter_tests::{open, read_stored};
use crate::collection::test_support::wait_until;
use crate::tray::{AppControl, Tray, TrayEvent, TraySink};

struct NullSink;

impl TraySink for NullSink {
    fn set_tooltip(&self, _: String) {}
}

struct NullApp;

impl AppControl for NullApp {
    fn restore_window(&self, _: &mut App) {}
    fn quit(&self, _: &mut App) {}
}

#[gpui_kit::test]
fn closing_to_the_tray_is_saved_and_applied_at_once(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    let (events, receiver) = unbounded_channel();
    cx.update(|_, cx| {
        let tray = Tray::with_parts(
            Box::new(NullSink),
            Box::new(NullApp),
            receiver,
            false,
            fixture.player.clone(),
            cx,
        );
        Tray::activate(tray, cx);
    });
    events.send(TrayEvent::Registered).unwrap();
    cx.run_until_parked();
    assert!(!cx.update(|_, cx| Tray::keeps_app_alive(cx)));

    fixture
        .settings
        .update(cx, |settings, cx| settings.set_minimize_to_tray(true, cx));

    wait_until(cx, |cx| read_stored(cx).minimize_to_tray);
    wait_until(cx, |cx| cx.update(|_, cx| Tray::keeps_app_alive(cx)));
    assert_eq!(fixture.events.borrow().as_slice(), [["minimize_to_tray"]]);

    fixture
        .settings
        .update(cx, |settings, cx| settings.set_minimize_to_tray(false, cx));

    wait_until(cx, |cx| !read_stored(cx).minimize_to_tray);
    wait_until(cx, |cx| !cx.update(|_, cx| Tray::keeps_app_alive(cx)));
}
