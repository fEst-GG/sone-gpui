use gpui_kit::base::Root;
use gpui_kit::{px, size, AppContext, Entity, TestAppContext, VisualTestContext};

use super::AboutModal;
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::collection::test_support::open_library;

fn open_modal(cx: &mut TestAppContext) -> (Entity<AboutModal>, &mut VisualTestContext) {
    open_library(cx, |_| {});
    cx.update(|cx| apply_theme(DEFAULT_THEME, cx));
    let modal = cx.new(AboutModal::new);
    modal.update(cx, |modal, cx| modal.open(cx));
    let view = modal.clone();
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(view, window, cx));
    cx.simulate_resize(size(px(1200.), px(900.)));
    draw(cx);
    (modal, cx)
}

fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let position = cx.debug_bounds(selector).unwrap().center();
    cx.simulate_click(position, Default::default());
    draw(cx);
}

#[gpui_kit::test]
fn every_link_opens_its_address(cx: &mut TestAppContext) {
    let (_, cx) = open_modal(cx);

    for (selector, url) in [
        (
            "about-version",
            "https://github.com/fEst-GG/sone-gpui/releases",
        ),
        (
            "about-license",
            "https://github.com/fEst-GG/sone-gpui/blob/master/LICENSE",
        ),
        ("about-author", "https://github.com/fEst-GG"),
        ("about-original", "https://github.com/lullabyX/sone"),
        ("about-patreon", "https://www.patreon.com/cw/fEst_GG"),
        ("about-github", "https://github.com/fEst-GG/sone-gpui"),
        (
            "about-issues",
            "https://github.com/fEst-GG/sone-gpui/issues",
        ),
    ] {
        click(cx, selector);
        assert_eq!(cx.opened_url().as_deref(), Some(url), "{selector}");
    }
}

#[gpui_kit::test]
fn the_close_button_the_backdrop_and_escape_close_it(cx: &mut TestAppContext) {
    let (modal, cx) = open_modal(cx);

    click(cx, "about-close");
    assert!(!modal.read_with(cx, |modal, _| modal.is_open()));

    modal.update(cx, |modal, cx| modal.open(cx));
    draw(cx);
    click(cx, "about-card");
    assert!(modal.read_with(cx, |modal, _| modal.is_open()));
    cx.simulate_click(gpui_kit::point(px(5.), px(5.)), Default::default());
    assert!(!modal.read_with(cx, |modal, _| modal.is_open()));

    modal.update(cx, |modal, cx| modal.open(cx));
    draw(cx);
    cx.simulate_keystrokes("escape");
    assert!(!modal.read_with(cx, |modal, _| modal.is_open()));
}
