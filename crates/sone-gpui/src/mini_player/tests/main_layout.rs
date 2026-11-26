use gpui_kit::{
    point, px, size, Entity, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext,
};

use super::window::shows_the_mini_player;
use super::{
    open_fixture, read_main_handle, read_window_title, toggle, visual_of, window_bounds,
    window_count,
};
use crate::collection::test_support::wait_until;
use crate::main_window::MainWindow;
use crate::navigation::{AppView, PlaylistSummary};
use crate::shell::Layout;
use crate::window_layout::{AdaptiveLayout, LayoutClass};

const SCROLL_DISTANCE: f32 = 2000.;

fn draw_frames(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.draw(cx).clear(cx);
        });
    }
}

fn read_layout(cx: &mut TestAppContext) -> Entity<Layout> {
    cx.update(|cx| {
        let root_view = MainWindow::view(cx).unwrap();
        root_view.read(cx).layout().unwrap().clone()
    })
}

fn read_offset(layout: &Entity<Layout>, cx: &VisualTestContext) -> f32 {
    layout.read_with(cx, |layout, cx| layout.scroll_offset(cx))
}

#[gpui_kit::test]
fn the_history_and_the_scroll_offset_of_the_page_survive_a_round_trip(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    let items: Vec<u64> = (1..=150).collect();
    fixture.server.state().add_playlist("p", "Road", &items);
    let playlist = AppView::Playlist {
        playlist: PlaylistSummary {
            uuid: "p".into(),
            title: "Road".into(),
            ..Default::default()
        },
        is_user_playlist: false,
    };
    let layout = read_layout(cx);
    let mut visual = visual_of(cx);
    let first_view = layout.read_with(&visual, |layout, _| layout.current_view().clone());
    layout.update(&mut visual, |layout, cx| {
        layout.navigate(playlist.clone(), cx)
    });
    wait_until(&mut visual, |cx| {
        cx.simulate_event(ScrollEvent {
            position: point(px(700.), px(400.)),
            delta: ScrollDelta::Pixels(point(px(0.), px(-SCROLL_DISTANCE))),
            ..Default::default()
        });
        draw_frames(cx);
        read_offset(&layout, cx) >= SCROLL_DISTANCE
    });
    let offset = read_offset(&layout, &visual);

    toggle(&fixture, cx);
    draw_frames(&mut visual);
    assert_eq!(window_count(cx), 1);
    toggle(&fixture, cx);
    draw_frames(&mut visual);

    assert_eq!(read_layout(cx), layout);
    assert_eq!(read_offset(&layout, &visual), offset);
    assert_eq!(
        layout.read_with(&visual, |layout, _| layout.current_view().clone()),
        playlist
    );
    layout.update(&mut visual, |layout, cx| layout.go_back(cx));
    assert_eq!(
        layout.read_with(&visual, |layout, _| layout.current_view().clone()),
        first_view
    );
}

#[gpui_kit::test]
fn a_window_closed_in_the_mini_player_opens_again_in_it(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    let main_size = window_bounds(cx).size;
    let root_view = cx.update(|cx| MainWindow::view(cx).unwrap());
    toggle(&fixture, cx);
    let handle = read_main_handle(cx);

    cx.update(|cx| {
        handle
            .update(cx, |_, window, cx| {
                MainWindow::prepare_close(window, cx);
                window.remove_window();
            })
            .unwrap()
    });
    cx.run_until_parked();
    assert_eq!(window_count(cx), 0);
    assert!(fixture.mini.read_with(cx, |mini, _| mini.is_open()));

    cx.update(MainWindow::show);
    cx.run_until_parked();
    assert_eq!(window_count(cx), 1);
    assert_eq!(cx.update(|cx| MainWindow::view(cx).unwrap()), root_view);
    assert!(shows_the_mini_player(cx));
    assert_eq!(read_window_title(cx).as_deref(), Some("SONE Miniplayer"));
    assert_eq!(window_bounds(cx).size, size(px(370.), px(195.)));

    toggle(&fixture, cx);
    assert_eq!(window_bounds(cx).size, main_size);
}

#[gpui_kit::test]
fn the_focus_of_the_main_layout_comes_back(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    let mut visual = visual_of(cx);
    let shell_focus = visual.update(|window, cx| window.focused(cx));
    visual.simulate_keystrokes("ctrl-k");
    draw_frames(&mut visual);
    let focus = visual.update(|window, cx| window.focused(cx));
    assert!(focus.is_some() && focus != shell_focus);

    toggle(&fixture, cx);
    assert_ne!(visual.update(|window, cx| window.focused(cx)), focus);
    toggle(&fixture, cx);
    draw_frames(&mut visual);

    assert_eq!(visual.update(|window, cx| window.focused(cx)), focus);
}

#[gpui_kit::test]
fn raising_the_window_keeps_the_mini_player(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    toggle(&fixture, cx);

    cx.update(MainWindow::show);
    cx.run_until_parked();

    assert_eq!(window_count(cx), 1);
    assert!(fixture.mini.read_with(cx, |mini, _| mini.is_open()));
    assert!(shows_the_mini_player(cx));
}

fn read_window_mode(cx: &mut TestAppContext) -> (bool, bool) {
    let handle = read_main_handle(cx);
    cx.update(|cx| {
        handle
            .update(cx, |_, window, _| {
                (window.is_maximized(), window.is_fullscreen())
            })
            .unwrap()
    })
}

#[gpui_kit::test]
fn a_round_trip_keeps_a_windowed_window_windowed(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);

    toggle(&fixture, cx);
    assert_eq!(read_window_mode(cx), (false, false));
    toggle(&fixture, cx);

    assert_eq!(read_window_mode(cx), (false, false));
}

#[gpui_kit::test]
fn a_round_trip_keeps_a_fullscreen_window_fullscreen(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    let handle = read_main_handle(cx);
    cx.update(|cx| {
        handle
            .update(cx, |_, window, _| window.toggle_fullscreen())
            .unwrap()
    });
    cx.run_until_parked();

    toggle(&fixture, cx);
    assert_eq!(read_window_mode(cx), (false, true));
    toggle(&fixture, cx);

    assert_eq!(read_window_mode(cx), (false, true));
}

fn read_size_class(cx: &mut TestAppContext) -> (LayoutClass, bool) {
    cx.update(|cx| {
        let layout = AdaptiveLayout::global(cx);
        let layout = layout.read(cx);
        (layout.class(), layout.is_short())
    })
}

#[gpui_kit::test]
fn the_mini_player_leaves_the_layout_class_alone(cx: &mut TestAppContext) {
    let fixture = open_fixture(cx, &[1]);
    let handle = read_main_handle(cx);
    cx.simulate_window_resize(handle, size(px(1240.), px(680.)));
    cx.run_until_parked();
    assert_eq!(read_size_class(cx), (LayoutClass::Wide, true));

    toggle(&fixture, cx);
    cx.simulate_window_resize(handle, size(px(300.), px(150.)));
    cx.run_until_parked();
    assert_eq!(read_size_class(cx), (LayoutClass::Wide, true));
    toggle(&fixture, cx);
    assert_eq!(read_size_class(cx), (LayoutClass::Wide, true));

    cx.simulate_window_resize(handle, size(px(620.), px(680.)));
    cx.run_until_parked();
    assert_eq!(read_size_class(cx), (LayoutClass::Mobile, true));
}
