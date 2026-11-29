use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::base::Root;
use gpui_kit::{
    point, px, size, AppContext, Entity, KeyUpEvent, Keystroke, Modifiers, Pixels, TestAppContext,
    VisualTestContext,
};

use super::nav::GROUPS;
use super::{SettingsSheet, SheetClosed, TabId};
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::collection::test_support::open_library;
use crate::playback::Player;
use crate::settings::AppSettings;

pub(super) struct Fixture {
    pub sheet: Entity<SettingsSheet>,
    pub close_count: Rc<Cell<usize>>,
}

pub(super) fn open_sheet(
    cx: &mut TestAppContext,
    window_size: (f32, f32),
) -> (Fixture, &mut VisualTestContext) {
    open_library(cx, |_| {});
    cx.update(|cx| apply_theme(DEFAULT_THEME, cx));
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    cx.update(|cx| AppSettings::init(player.clone(), cx));
    let sheet = cx.new(|cx| SettingsSheet::new(TabId::Playback, player, cx));
    let close_count = Rc::new(Cell::new(0));
    let counter = close_count.clone();
    cx.update(|cx| {
        cx.subscribe(&sheet, move |_, _: &SheetClosed, _| {
            counter.set(counter.get() + 1)
        })
        .detach()
    });
    let view = sheet.clone();
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(view, window, cx));
    cx.simulate_resize(size(px(window_size.0), px(window_size.1)));
    draw(cx);
    (Fixture { sheet, close_count }, cx)
}

pub(super) fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

pub(super) fn press(cx: &mut VisualTestContext, key: &'static str) {
    cx.simulate_keystrokes(key);
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse(key).unwrap(),
    });
    draw(cx);
}

pub(super) fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).unwrap();
    cx.simulate_click(bounds.center(), Modifiers::default());
    draw(cx);
}

fn measure_width(cx: &mut VisualTestContext, selector: &'static str) -> f32 {
    f32::from(cx.debug_bounds(selector).unwrap().size.width)
}

fn measure_height(cx: &mut VisualTestContext, selector: &'static str) -> f32 {
    f32::from(cx.debug_bounds(selector).unwrap().size.height)
}

#[gpui_kit::test]
fn the_groups_list_the_tabs_in_order_with_the_playback_tab_active(cx: &mut TestAppContext) {
    let (opened, cx) = open_sheet(cx, (1200., 800.));

    let tabs: Vec<TabId> = GROUPS
        .iter()
        .flat_map(|(_, tabs)| tabs.iter().copied())
        .collect();
    assert_eq!(
        tabs.iter().map(|tab| tab.label()).collect::<Vec<_>>(),
        [
            "Playback",
            "Appearance",
            "Scrobbling",
            "Discord",
            "MCP",
            "OBS Overlay",
            "General",
            "Network",
            "Utilities"
        ]
    );
    let top_edges: Vec<Pixels> = tabs
        .iter()
        .map(|tab| cx.debug_bounds(tab.key()).unwrap().origin.y)
        .collect();
    assert!(top_edges.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(
        opened.sheet.read_with(cx, |sheet, _| sheet.active_tab),
        TabId::Playback
    );
    assert!(cx.debug_bounds("settings-tab-playback-strip").is_some());
    assert!(cx.debug_bounds("settings-tab-appearance-strip").is_none());
}

#[gpui_kit::test]
fn clicking_a_tab_activates_it_and_moves_the_strip(cx: &mut TestAppContext) {
    let (opened, cx) = open_sheet(cx, (1200., 800.));

    click(cx, "settings-tab-network");

    assert_eq!(
        opened.sheet.read_with(cx, |sheet, _| sheet.active_tab),
        TabId::Network
    );
    assert!(cx.debug_bounds("settings-tab-network-strip").is_some());
    assert!(cx.debug_bounds("settings-tab-playback-strip").is_none());
    assert_eq!(opened.close_count.get(), 0);
}

#[gpui_kit::test]
fn escape_closes_the_sheet_once(cx: &mut TestAppContext) {
    let (opened, cx) = open_sheet(cx, (1200., 800.));

    cx.simulate_keystrokes("escape");

    assert_eq!(opened.close_count.get(), 1);
}

#[gpui_kit::test]
fn the_close_button_closes_the_sheet(cx: &mut TestAppContext) {
    let (opened, cx) = open_sheet(cx, (1200., 800.));

    click(cx, "settings-close");

    assert_eq!(opened.close_count.get(), 1);
}

#[gpui_kit::test]
fn a_press_on_the_backdrop_closes_but_a_press_in_the_panel_does_not(cx: &mut TestAppContext) {
    let (opened, cx) = open_sheet(cx, (1200., 800.));

    click(cx, "settings-content");
    click(cx, "settings-tab-appearance");
    assert_eq!(opened.close_count.get(), 0);

    cx.simulate_click(point(px(20.), px(20.)), Modifiers::default());
    assert_eq!(opened.close_count.get(), 1);
}

#[gpui_kit::test]
fn the_panel_is_800_by_740_in_a_large_window(cx: &mut TestAppContext) {
    let (_, cx) = open_sheet(cx, (1200., 900.));

    assert_eq!(measure_width(cx, "settings-panel"), 800.);
    assert_eq!(measure_height(cx, "settings-panel"), 740.);
}

#[gpui_kit::test]
fn the_panel_takes_94_percent_of_a_short_window_and_all_of_a_narrow_one(cx: &mut TestAppContext) {
    let (_, cx) = open_sheet(cx, (600., 500.));

    assert_eq!(measure_width(cx, "settings-panel"), 600.);
    assert!((measure_height(cx, "settings-panel") - 470.).abs() < 0.5);
}

#[gpui_kit::test]
fn tab_reaches_the_close_button_first(cx: &mut TestAppContext) {
    let (opened, cx) = open_sheet(cx, (1200., 800.));
    let panel = opened
        .sheet
        .read_with(cx, |sheet, _| sheet.focus_handle.clone());
    cx.update(|window, cx| window.focus(&panel, cx));

    cx.simulate_keystrokes("tab");
    press(cx, "enter");
    assert_eq!(opened.close_count.get(), 1);
}

#[gpui_kit::test]
fn space_on_the_second_tab_stop_after_the_close_button_activates_appearance(
    cx: &mut TestAppContext,
) {
    let (opened, cx) = open_sheet(cx, (1200., 800.));
    let panel = opened
        .sheet
        .read_with(cx, |sheet, _| sheet.focus_handle.clone());
    cx.update(|window, cx| window.focus(&panel, cx));

    for _ in 0..3 {
        cx.simulate_keystrokes("tab");
    }
    press(cx, "space");

    assert_eq!(
        opened.sheet.read_with(cx, |sheet, _| sheet.active_tab),
        TabId::Appearance
    );
}
