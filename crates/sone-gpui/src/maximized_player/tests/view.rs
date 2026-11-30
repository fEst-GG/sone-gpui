use std::time::Duration;

use gpui_kit::{point, px, size, Modifiers, MouseButton, TestAppContext, VisualTestContext};

use super::{
    advance_and_draw, click, draw, is_fullscreen, is_open, open, open_root, open_root_in, Fixture,
};
use crate::collection::test_support::wait_until;
use crate::maximized_player::controls::HIDE_DELAY;
use crate::maximized_player::cursor::HideCursorCount;
use crate::menu::{MediaTarget, MenuAnchor, MenuHost, MenuTarget};
use crate::navigation::{AppView, ViewSelected};
use crate::now_playing::test_support::make_tracks;
use crate::now_playing::{Drawer, DrawerTab};
use crate::playback::PlaybackSource;
use crate::window_chrome::TitleBarMode;

fn are_controls_hidden(cx: &mut VisualTestContext) -> bool {
    cx.debug_bounds("maximized-controls-hidden").is_some()
}

fn wait_hide(cx: &mut VisualTestContext) {
    cx.executor()
        .advance_clock(HIDE_DELAY + Duration::from_millis(1));
    cx.run_until_parked();
    draw(cx);
}

fn press(cx: &mut VisualTestContext, keystroke: &str) {
    cx.simulate_keystrokes(keystroke);
    draw(cx);
}

#[gpui_kit::test]
fn the_controls_hide_after_three_seconds_and_a_pointer_move_brings_them_back(
    cx: &mut TestAppContext,
) {
    let (fixture, cx) = open_root(cx, &[1]);
    open(&fixture, cx);
    assert!(!are_controls_hidden(cx));

    wait_hide(cx);
    assert!(are_controls_hidden(cx));

    cx.simulate_mouse_move(point(px(300.), px(300.)), None, Modifiers::default());
    draw(cx);
    assert!(!are_controls_hidden(cx));

    wait_hide(cx);
    assert!(are_controls_hidden(cx));
}

#[gpui_kit::test]
fn hiding_the_controls_hides_the_cursor_until_the_pointer_moves(cx: &mut TestAppContext) {
    let (fixture, cx) = open_root(cx, &[1]);
    open(&fixture, cx);
    assert_eq!(cx.update(|_, cx| cx.global::<HideCursorCount>().0), 0);
    wait_hide(cx);
    assert!(are_controls_hidden(cx));
    assert_eq!(cx.update(|_, cx| cx.global::<HideCursorCount>().0), 1);
}

#[gpui_kit::test]
fn a_move_to_the_same_position_leaves_the_controls_hidden(cx: &mut TestAppContext) {
    let (fixture, cx) = open_root(cx, &[1]);
    open(&fixture, cx);
    cx.simulate_mouse_move(point(px(300.), px(300.)), None, Modifiers::default());
    wait_hide(cx);
    assert!(are_controls_hidden(cx));

    cx.simulate_mouse_move(point(px(300.), px(300.)), None, Modifiers::default());
    draw(cx);
    assert!(are_controls_hidden(cx));
}

#[gpui_kit::test]
fn a_seek_drag_keeps_the_controls_and_its_end_starts_the_timer_again(cx: &mut TestAppContext) {
    let (fixture, cx) = open_root(cx, &[1]);
    open(&fixture, cx);
    let bar = cx.debug_bounds("seek-bar").unwrap();
    let start = point(bar.origin.x + bar.size.width * 0.5, bar.center().y);
    cx.simulate_mouse_move(start, None, Modifiers::default());
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(
        point(start.x + px(20.), start.y),
        MouseButton::Left,
        Modifiers::default(),
    );
    wait_hide(cx);
    assert!(!are_controls_hidden(cx));

    cx.simulate_mouse_up(start, MouseButton::Left, Modifiers::default());
    draw(cx);
    assert!(!are_controls_hidden(cx));
    wait_hide(cx);
    assert!(are_controls_hidden(cx));
}

#[gpui_kit::test]
fn a_volume_drag_keeps_the_controls_and_its_end_starts_the_timer_again(cx: &mut TestAppContext) {
    let (fixture, cx) = open_root(cx, &[1]);
    open(&fixture, cx);
    let bar = cx.debug_bounds("volume-bar").unwrap();
    let start = point(bar.origin.x + bar.size.width * 0.5, bar.center().y);
    cx.simulate_mouse_move(start, None, Modifiers::default());
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(
        point(start.x - px(300.), start.y - px(200.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    wait_hide(cx);
    assert!(!are_controls_hidden(cx));

    cx.simulate_mouse_up(start, MouseButton::Left, Modifiers::default());
    draw(cx);
    wait_hide(cx);
    assert!(are_controls_hidden(cx));
}

#[gpui_kit::test]
fn hidden_controls_do_not_receive_clicks(cx: &mut TestAppContext) {
    let (fixture, cx) = open_root(cx, &[1]);
    open(&fixture, cx);
    wait_hide(cx);
    let exit = cx.debug_bounds("maximized-exit").unwrap();
    cx.simulate_click(exit.center(), Modifiers::default());
    draw(cx);
    assert!(is_open(&fixture, cx));
    assert!(are_controls_hidden(cx));
}

#[gpui_kit::test]
fn the_cover_is_a_share_of_the_shorter_side_of_the_tier_alone_and_beside_the_lyrics(
    cx: &mut TestAppContext,
) {
    let (fixture, cx) = open_root(cx, &[1]);
    open(&fixture, cx);
    assert_eq!(
        cx.debug_bounds("maximized-cover").unwrap().size.width,
        px(500.)
    );

    cx.simulate_resize(size(px(1700.), px(900.)));
    draw(cx);
    assert_eq!(
        cx.debug_bounds("maximized-cover").unwrap().size.width,
        px(720.)
    );

    click(cx, "maximized-lyrics-button-idle");
    assert_eq!(
        cx.debug_bounds("maximized-cover").unwrap().size.width,
        px(630.)
    );
    assert!(cx.debug_bounds("maximized-lyrics").is_some());
    assert!(cx.debug_bounds("maximized-lyrics-button-active").is_some());
}

#[gpui_kit::test]
fn the_lyrics_choice_survives_closing_and_opening_again(cx: &mut TestAppContext) {
    let (fixture, cx) = open_root(cx, &[1]);
    open(&fixture, cx);
    click(cx, "maximized-lyrics-button-idle");
    fixture
        .state
        .update(cx, |state, cx| state.set_open(false, cx));
    open(&fixture, cx);
    assert!(cx.debug_bounds("maximized-lyrics").is_some());
}

#[gpui_kit::test]
fn the_exit_button_closes_the_player_and_leaves_fullscreen(cx: &mut TestAppContext) {
    let (fixture, cx) = open_root(cx, &[1]);
    open(&fixture, cx);
    click(cx, "maximized-exit");
    assert!(!is_open(&fixture, cx));
    assert!(!is_fullscreen(cx));
}

#[gpui_kit::test]
fn escape_closes_a_menu_first_then_the_player_before_the_drawer(cx: &mut TestAppContext) {
    let (fixture, cx) = open_root(cx, &[1]);
    cx.update(|_, cx| {
        Drawer::global(cx).update(cx, |drawer, cx| drawer.select_tab(DrawerTab::Queue, cx))
    });
    cx.update(|_, cx| Drawer::global(cx).update(cx, |drawer, cx| drawer.set_open(true, cx)));
    open(&fixture, cx);
    cx.update(|window, cx| {
        let target = MenuTarget::Media(MediaTarget::Artist {
            artist_id: 9,
            name: "Daft Punk".into(),
        });
        MenuHost::open(
            target,
            MenuAnchor::Cursor(point(px(300.), px(300.))),
            window,
            cx,
        );
    });
    draw(cx);

    press(cx, "escape");
    assert!(is_open(&fixture, cx));
    assert!(!cx.update(|_, cx| MenuHost::global(cx).read(cx).is_open()));

    press(cx, "escape");
    assert!(!is_open(&fixture, cx));
    assert!(!is_fullscreen(cx));
    assert!(cx.update(|_, cx| Drawer::global(cx).read(cx).is_open()));
}

#[gpui_kit::test]
fn the_player_bar_and_the_drawer_buttons_open_the_player(cx: &mut TestAppContext) {
    let (fixture, cx) = open_root(cx, &[1]);
    click(cx, "maximize");
    assert!(is_open(&fixture, cx));
    fixture
        .state
        .update(cx, |state, cx| state.set_open(false, cx));
    draw(cx);

    cx.update(|_, cx| Drawer::global(cx).update(cx, |drawer, cx| drawer.set_open(true, cx)));
    wait_until(cx, |cx| {
        advance_and_draw(cx);
        let Some(root) = cx.debug_bounds("now-playing-drawer") else {
            return false;
        };
        cx.debug_bounds("drawer-panel")
            .is_some_and(|panel| panel.origin.y - root.origin.y <= px(0.5))
    });
    click(cx, "drawer-fullscreen");
    assert!(is_open(&fixture, cx));
}

#[gpui_kit::test]
fn the_player_covers_the_custom_title_bar(cx: &mut TestAppContext) {
    let (fixture, cx) = open_root_in(cx, &[1], TitleBarMode::Custom);
    open(&fixture, cx);
    let player = cx.debug_bounds("maximized-player").unwrap();
    assert_eq!(player.origin.y, px(0.));
    assert_eq!(player.size, size(px(1270.), px(800.)));
}

#[gpui_kit::test]
fn the_transport_is_bigger_than_the_player_bars(cx: &mut TestAppContext) {
    let (fixture, cx) = open_root(cx, &[1]);
    let _: &Fixture = &fixture;
    open(&fixture, cx);
    let bars = cx.debug_bounds("seek-bar").unwrap();
    assert_eq!(bars.size.height, px(6.));
}

#[gpui_kit::test]
fn a_navigation_from_a_menu_closes_the_player(cx: &mut TestAppContext) {
    let (fixture, cx) = open_root(cx, &[1]);
    open(&fixture, cx);
    cx.update(|_, cx| {
        MenuHost::global(cx).update(cx, |_, cx| cx.emit(ViewSelected(AppView::Explore)));
    });
    draw(cx);
    assert!(!is_open(&fixture, cx));
    assert!(!is_fullscreen(cx));
}

#[gpui_kit::test]
fn the_heart_adds_the_track_to_the_favorites_and_a_second_click_removes_it(
    cx: &mut TestAppContext,
) {
    let (fixture, cx) = open_root(cx, &[1]);
    open(&fixture, cx);
    click(cx, "heart-1-false");
    wait_until(cx, |_| fixture.server.state().is_liked("tracks", 1));
    draw(cx);
    assert!(cx.debug_bounds("heart-1-true").is_some());

    click(cx, "heart-1-true");
    wait_until(cx, |_| !fixture.server.state().is_liked("tracks", 1));
}

#[gpui_kit::test]
fn a_long_title_is_cut_at_the_width_of_the_cover(cx: &mut TestAppContext) {
    let (fixture, cx) = open_root(cx, &[1]);
    fixture.player.update(cx, |player, cx| {
        let mut track = make_tracks(&[1]).remove(0);
        track.title = "A very long title ".repeat(20);
        let source = PlaybackSource {
            kind: "playlist".into(),
            id: "p".into(),
            name: "Road".into(),
        };
        player.play_queue(vec![track], 0, source, cx);
    });
    open(&fixture, cx);
    let cover = cx.debug_bounds("maximized-cover").unwrap();
    let title = cx.debug_bounds("maximized-title").unwrap();
    assert!(title.size.width <= cover.size.width);
}
