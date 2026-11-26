use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::base::Root;
use gpui_kit::{
    div, px, size, AppContext, Context, Entity, IntoElement, Modifiers, ParentElement, Render,
    Styled, TestAppContext, VisualTestContext, Window,
};

use super::{EntryOpened, LogOutRequested, MenuEntry, UserMenu};
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::artwork::ArtworkCache;
use crate::collection::test_support::open_library;
use crate::navigation::{AppView, ViewSelected};
use crate::playback::Player;
use crate::settings::AppSettings;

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

#[derive(Default)]
struct Events {
    views: Vec<AppView>,
    entries: Vec<MenuEntry>,
    log_outs: usize,
}

fn open_menu(cx: &mut TestAppContext) -> (Rc<RefCell<Events>>, &mut VisualTestContext) {
    open_library(cx, |_| {});
    cx.update(|cx| {
        apply_theme(DEFAULT_THEME, cx);
        cx.set_global(ArtworkCache::default());
    });
    let (_, player_events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(player_events, 1., "LOSSLESS".into(), false, cx));
    cx.update(|cx| AppSettings::init(player, cx));
    let menu = cx.new(|_| UserMenu::new());
    let events = Rc::new(RefCell::new(Events::default()));
    let log = events.clone();
    let subscriptions = cx.update(|cx| {
        let views = log.clone();
        let entries = log.clone();
        let log_outs = log.clone();
        (
            cx.subscribe(&menu, move |_, ViewSelected(view), _| {
                views.borrow_mut().views.push(view.clone())
            }),
            cx.subscribe(&menu, move |_, EntryOpened(entry), _| {
                entries.borrow_mut().entries.push(*entry)
            }),
            cx.subscribe(&menu, move |_, _: &LogOutRequested, _| {
                log_outs.borrow_mut().log_outs += 1
            }),
        )
    });
    std::mem::forget(subscriptions);
    let (_, cx) =
        cx.add_window_view(|window, cx| Root::new(cx.new(|_| Harness { menu }), window, cx));
    cx.simulate_resize(size(px(600.), px(400.)));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    (events, cx)
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).unwrap();
    cx.simulate_click(bounds.center(), Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

#[gpui_kit::test]
fn the_log_out_entry_asks_the_shell_to_sign_out(cx: &mut TestAppContext) {
    let (events, cx) = open_menu(cx);
    assert!(cx.debug_bounds("user-menu-logout").is_none());

    click(cx, "user-menu-button");
    click(cx, "user-menu-logout");

    assert_eq!(events.borrow().log_outs, 1);
    assert!(
        cx.debug_bounds("user-menu-logout").is_none(),
        "the menu closes after the choice"
    );
}

#[gpui_kit::test]
fn the_profile_row_opens_the_profile_view(cx: &mut TestAppContext) {
    let (events, cx) = open_menu(cx);

    click(cx, "user-menu-button");
    click(cx, "user-menu-profile");

    assert_eq!(events.borrow().views, vec![AppView::Profile]);
}

#[gpui_kit::test]
fn clicking_the_avatar_again_closes_the_menu(cx: &mut TestAppContext) {
    let (_, cx) = open_menu(cx);

    click(cx, "user-menu-button");
    assert!(cx.debug_bounds("user-menu-profile").is_some());
    click(cx, "user-menu-button");

    assert!(cx.debug_bounds("user-menu-profile").is_none());
}

#[gpui_kit::test]
fn the_settings_entry_is_reported_for_the_placeholder_overlay(cx: &mut TestAppContext) {
    let (events, cx) = open_menu(cx);
    click(cx, "user-menu-button");

    click(cx, "user-menu-Settings");

    assert_eq!(events.borrow().entries, vec![MenuEntry::Settings]);
}

#[gpui_kit::test]
fn a_click_away_from_the_menu_closes_it(cx: &mut TestAppContext) {
    let (_, cx) = open_menu(cx);
    click(cx, "user-menu-button");
    assert!(cx.debug_bounds("user-menu-profile").is_some());

    let away = gpui_kit::point(px(20.), px(300.));
    cx.simulate_mouse_move(away, None, Modifiers::default());
    cx.simulate_click(away, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert!(cx.debug_bounds("user-menu-profile").is_none());
}

#[gpui_kit::test]
fn the_menu_stays_inside_a_narrow_window(cx: &mut TestAppContext) {
    let (_, cx) = open_menu(cx);
    cx.simulate_resize(size(px(300.), px(500.)));
    cx.update(|window, cx| window.draw(cx).clear(cx));

    click(cx, "user-menu-button");

    let row = cx.debug_bounds("user-menu-profile").unwrap();
    assert!(row.left() >= px(0.) && row.right() <= px(300.));
}

#[gpui_kit::test]
fn the_entries_are_as_tall_as_the_context_menu_rows(cx: &mut TestAppContext) {
    let (_, cx) = open_menu(cx);
    click(cx, "user-menu-button");

    for selector in ["user-menu-Settings", "user-menu-logout"] {
        let bounds = cx.debug_bounds(selector).expect(selector);
        assert_eq!(f32::from(bounds.size.height), 41., "{selector}");
    }
}
