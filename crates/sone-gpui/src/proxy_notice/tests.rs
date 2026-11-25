use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::base::Root;
use gpui_kit::{px, size, AppContext, Entity, TestAppContext, VisualTestContext};
use sone_net::proxy::ProxyStatus;

use super::notice::{describe, Tone};
use super::{NetworkSettingsRequested, ProxyNotice};
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::backend::AppState;
use crate::collection::test_support::{open_library, wait_until};
use crate::playback::Player;
use crate::settings::AppSettings;

fn open_notice(
    offers_settings: bool,
    cx: &mut TestAppContext,
) -> (Entity<ProxyNotice>, &mut VisualTestContext) {
    open_library(cx, |_| {});
    cx.update(|cx| apply_theme(DEFAULT_THEME, cx));
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    cx.update(|cx| AppSettings::init(player, cx));
    cx.update(|cx| {
        AppSettings::global(cx).update(cx, |settings, _| {
            settings.use_test_proxy_probe("http://api.invalid/v1/ping")
        })
    });
    let notice = cx.new(|cx| ProxyNotice::new(offers_settings, cx));
    let view = notice.clone();
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(view, window, cx));
    cx.simulate_resize(size(px(1200.), px(300.)));
    draw(cx);
    (notice, cx)
}

fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn is_shown(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    draw(cx);
    cx.debug_bounds(selector).is_some()
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let position = cx.debug_bounds(selector).unwrap().center();
    cx.simulate_click(position, Default::default());
    draw(cx);
}

#[test]
fn only_a_blocked_or_unreachable_proxy_has_a_notice() {
    let blocked_notice = describe(&ProxyStatus::Blocked {
        reason: "  bad port ".into(),
    })
    .unwrap();
    let unreachable = describe(&ProxyStatus::Unreachable {
        endpoint: "proxy.example:8080".into(),
    })
    .unwrap();

    assert_eq!(
        (
            blocked_notice.tone,
            blocked_notice.detail.as_str(),
            blocked_notice.key.as_str()
        ),
        (Tone::Blocked, "bad port", "blocked:bad port")
    );
    assert_eq!(
        (unreachable.tone, unreachable.key.as_str()),
        (Tone::Unreachable, "unreachable:proxy.example:8080")
    );
    assert!(unreachable.headline.ends_with("at proxy.example:8080."));
    assert_eq!(describe(&ProxyStatus::Off), None);
    assert_eq!(describe(&ProxyStatus::Active { degraded: vec![] }), None);
}

#[test]
fn a_blocked_proxy_without_a_reason_still_says_something() {
    let notice = describe(&ProxyStatus::Blocked { reason: " ".into() }).unwrap();

    assert_eq!(notice.detail, "The proxy settings are unusable");
}

#[gpui_kit::test]
fn a_blocked_proxy_shows_the_bar_and_turning_it_off_hides_it(cx: &mut TestAppContext) {
    let (_, cx) = open_notice(true, cx);
    assert!(is_shown(cx, "proxy-notice"));

    click(cx, "proxy-notice-turn-off");

    wait_until(cx, |cx| !is_shown(cx, "proxy-notice"));
}

#[gpui_kit::test]
fn the_dismiss_button_hides_the_bar(cx: &mut TestAppContext) {
    let (_, cx) = open_notice(true, cx);

    click(cx, "proxy-notice-dismiss");

    assert!(!is_shown(cx, "proxy-notice"));
}

#[gpui_kit::test]
fn without_a_settings_screen_the_bar_offers_only_turning_the_proxy_off(cx: &mut TestAppContext) {
    let (_, cx) = open_notice(false, cx);

    assert!(is_shown(cx, "proxy-notice-turn-off"));
    assert!(!is_shown(cx, "proxy-notice-dismiss"));
    assert!(!is_shown(cx, "proxy-notice-settings"));
}

#[gpui_kit::test]
fn the_settings_button_asks_for_the_network_tab(cx: &mut TestAppContext) {
    let (notice, cx) = open_notice(true, cx);
    let requests = Rc::new(Cell::new(0));
    let counter = requests.clone();
    cx.update(|_, cx| {
        cx.subscribe(&notice, move |_, _: &NetworkSettingsRequested, _| {
            counter.set(counter.get() + 1)
        })
        .detach()
    });

    click(cx, "proxy-notice-settings");

    assert_eq!(requests.get(), 1);
}

#[gpui_kit::test]
fn a_failed_save_lets_the_proxy_be_turned_off_again(cx: &mut TestAppContext) {
    let (notice, cx) = open_notice(true, cx);
    let path = cx.update(|_, cx| AppState::global(cx).settings_file.path().to_path_buf());
    std::fs::write(&path, b"SONE\x01 foreign").unwrap();

    click(cx, "proxy-notice-turn-off");
    wait_until(cx, |cx| {
        !notice.read_with(cx, |notice, _| notice.is_turning_off)
    });

    assert!(is_shown(cx, "proxy-notice-turn-off"));
}

#[gpui_kit::test]
fn leaving_the_app_brings_a_dismissed_bar_back(cx: &mut TestAppContext) {
    let (notice, cx) = open_notice(true, cx);
    click(cx, "proxy-notice-dismiss");

    notice.update(cx, |notice, cx| notice.set_offers_settings(false, cx));

    assert!(is_shown(cx, "proxy-notice"));
}
