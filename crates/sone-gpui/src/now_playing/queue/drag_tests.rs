use gpui_kit::{point, px, TestAppContext};

use super::tests::{center, open_queue, press_and_move, queue_ids, release};
use crate::collection::test_support::wait_until;
use crate::now_playing::test_support::{advance_and_draw, draw};
use crate::now_playing::Drawer;

#[gpui_kit::test]
fn dragging_a_row_down_moves_it_after_the_row_it_is_dropped_on(cx: &mut TestAppContext) {
    let (fixture, cx) = open_queue(cx, &[1, 2, 3, 4], &[]);
    assert_eq!(queue_ids(&fixture, cx).0, [2, 3, 4]);
    let target = center(cx, "queue-item-2");

    press_and_move(cx, "queue-item-0", target);
    assert!(cx.debug_bounds("drop-line-below").is_some());
    assert!(cx.debug_bounds("drop-line-above").is_none());
    release(cx, target);

    assert_eq!(queue_ids(&fixture, cx).0, [3, 4, 2]);
}

#[gpui_kit::test]
fn dragging_a_row_up_shows_the_line_above_the_target(cx: &mut TestAppContext) {
    let (fixture, cx) = open_queue(cx, &[1, 2, 3, 4], &[]);
    let target = center(cx, "queue-item-0");

    press_and_move(cx, "queue-item-2", target);
    assert!(cx.debug_bounds("drop-line-above").is_some());
    release(cx, target);

    assert_eq!(queue_ids(&fixture, cx).0, [4, 2, 3]);
}

#[gpui_kit::test]
fn dropping_across_the_divider_moves_the_row_between_the_sections(cx: &mut TestAppContext) {
    let (fixture, cx) = open_queue(cx, &[1, 2, 3], &[9]);
    let target = center(cx, "queue-item-2");

    press_and_move(cx, "queue-item-0", target);
    release(cx, target);

    assert_eq!(queue_ids(&fixture, cx), (vec![2, 3, 9], 0));
    assert!(cx.debug_bounds("queue-divider-source").is_none());
}

#[gpui_kit::test]
fn dropping_a_context_row_on_a_manual_row_joins_the_manual_queue(cx: &mut TestAppContext) {
    let (fixture, cx) = open_queue(cx, &[1, 2, 3], &[9]);
    let target = center(cx, "queue-item-0");

    press_and_move(cx, "queue-item-2", target);
    release(cx, target);

    assert_eq!(queue_ids(&fixture, cx), (vec![3, 9, 2], 2));
}

#[gpui_kit::test]
fn escape_cancels_a_drag(cx: &mut TestAppContext) {
    let (fixture, cx) = open_queue(cx, &[1, 2, 3, 4], &[]);
    let target = center(cx, "queue-item-2");

    press_and_move(cx, "queue-item-0", target);
    cx.simulate_keystrokes("escape");
    draw(cx);
    release(cx, target);

    assert_eq!(queue_ids(&fixture, cx).0, [2, 3, 4]);
    assert!(cx.debug_bounds("drop-line-below").is_none());
    assert!(cx.update(|_, cx| Drawer::global(cx).read(cx).is_open()));
}

#[gpui_kit::test]
fn a_drop_outside_the_list_changes_nothing(cx: &mut TestAppContext) {
    let (fixture, cx) = open_queue(cx, &[1, 2, 3, 4], &[]);
    let outside_point = point(px(100.), px(300.));

    press_and_move(cx, "queue-item-0", outside_point);
    assert!(cx.debug_bounds("drop-line-below").is_none());
    release(cx, outside_point);

    assert_eq!(queue_ids(&fixture, cx).0, [2, 3, 4]);
    assert_eq!(
        cx.debug_bounds("queue-item-0").unwrap().size.height,
        px(56.)
    );
}

#[gpui_kit::test]
fn a_drag_near_the_bottom_edge_scrolls_the_list(cx: &mut TestAppContext) {
    let ids: Vec<u64> = (1..=60).collect();
    let (_fixture, cx) = open_queue(cx, &ids, &[]);
    let start = cx.debug_bounds("queue-item-0").unwrap().origin.y;
    let view = cx.debug_bounds("queue-view").unwrap();
    let edge = point(view.center().x, view.bottom() - px(4.));

    press_and_move(cx, "queue-item-0", edge);
    wait_until(cx, |cx| {
        advance_and_draw(cx);
        cx.debug_bounds("queue-item-0")
            .is_none_or(|bounds| bounds.origin.y < start - px(100.))
    });
    release(cx, edge);
}

#[gpui_kit::test]
fn a_change_of_the_queue_during_a_drag_does_not_change_which_row_moves(cx: &mut TestAppContext) {
    let (fixture, cx) = open_queue(cx, &[1, 2, 3, 4], &[]);
    let target = center(cx, "queue-item-1");

    press_and_move(cx, "queue-item-1", target);
    fixture
        .player
        .update(cx, |player, cx| player.remove_from_queue(0, cx));
    draw(cx);
    let target = center(cx, "queue-item-1");
    release(cx, target);

    assert_eq!(queue_ids(&fixture, cx).0, [4, 3]);
}
