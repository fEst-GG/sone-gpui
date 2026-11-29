use gpui_kit::{
    point, px, Modifiers, MouseButton, Pixels, ScrollDelta, ScrollEvent, TestAppContext,
    VisualTestContext,
};

use super::tests::{measure_sidebar_width, open_sidebar, store_playlists};

fn open_long_library(cx: &mut TestAppContext) -> &mut VisualTestContext {
    let titles: Vec<String> = (0..60).map(|index| format!("Playlist {index}")).collect();
    let cx = open_sidebar(cx, |store| store_playlists(store, &titles)).1;
    cx.simulate_event(ScrollEvent {
        position: point(px(140.), px(400.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(-60.))),
        ..Default::default()
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx
}

fn drag_from(cx: &mut VisualTestContext, x: Pixels, y: Pixels) {
    cx.simulate_mouse_move(point(x, y), None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_mouse_down(point(x, y), MouseButton::Left, Modifiers::default());
    for step in 1..=4 {
        let position = point(x + px(10. * step as f32), y + px(30. * step as f32));
        cx.simulate_mouse_move(position, Some(MouseButton::Left), Modifiers::default());
    }
    cx.simulate_mouse_up(
        point(x + px(40.), y + px(120.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn list_top(cx: &mut VisualTestContext) -> Pixels {
    cx.debug_bounds("library-list").unwrap().top()
}

fn rendered_rows(cx: &mut VisualTestContext) -> Vec<usize> {
    cx.update(|window, cx| window.draw(cx).clear(cx));
    (0..60)
        .filter(|index| {
            let selector: &'static str =
                Box::leak(format!("sidebar-playlist-p{index}").into_boxed_str());
            cx.debug_bounds(selector).is_some()
        })
        .collect()
}

fn row_top(cx: &mut VisualTestContext) -> Pixels {
    cx.debug_bounds("sidebar-playlist-p0").unwrap().top()
}

#[gpui_kit::test]
fn a_press_anywhere_in_the_edge_resizes_and_never_scrolls(cx: &mut TestAppContext) {
    let cx = open_long_library(cx);
    let row_before = row_top(cx);
    let y = list_top(cx) + px(40.);

    for offset in [0.5, 4., 7.5] {
        let width_before = measure_sidebar_width(cx);
        let x = cx.debug_bounds("sidebar-edge").unwrap().left() + px(offset);
        drag_from(cx, x, y);

        assert!(
            measure_sidebar_width(cx) > width_before,
            "a press {offset}px into the edge did not resize"
        );
        assert_eq!(
            row_top(cx),
            row_before,
            "a press {offset}px into the edge scrolled"
        );
    }
}

#[gpui_kit::test]
fn the_scrollbar_thumb_outside_the_edge_still_drags_the_list(cx: &mut TestAppContext) {
    let cx = open_long_library(cx);
    let edge = cx.debug_bounds("sidebar-edge").unwrap();
    let width_before = measure_sidebar_width(cx);
    let rows_before = rendered_rows(cx);

    let y = list_top(cx) + px(40.);
    drag_from(cx, edge.left() - px(4.), y);

    assert_eq!(measure_sidebar_width(cx), width_before);
    assert_ne!(
        rendered_rows(cx),
        rows_before,
        "the thumb did not drag the list"
    );
}
