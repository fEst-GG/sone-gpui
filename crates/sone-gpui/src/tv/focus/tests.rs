use gpui_kit::{point, px, size, Bounds, Pixels};

use super::geometry::{calculate_reveal_offset, pick_next};
use super::{Direction, FocusRing, Target};

fn build_rect(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
    Bounds::new(point(px(x), px(y)), size(px(width), px(height)))
}

fn build_grid() -> Vec<Bounds<Pixels>> {
    (0..2)
        .flat_map(|row| {
            (0..3)
                .map(move |column| build_rect(column as f32 * 120., row as f32 * 120., 100., 100.))
        })
        .collect()
}

#[test]
fn a_move_picks_the_nearest_box_that_way_and_stops_at_the_edge() {
    let boxes = build_grid();
    let cases = [
        (0, Direction::Right, Some(1)),
        (1, Direction::Down, Some(4)),
        (4, Direction::Left, Some(3)),
        (5, Direction::Up, Some(2)),
        (2, Direction::Right, None),
        (0, Direction::Up, None),
        (3, Direction::Left, None),
        (4, Direction::Down, None),
    ];
    for (origin_index, direction, expected) in cases {
        let others: Vec<_> = boxes
            .iter()
            .copied()
            .enumerate()
            .filter(|(index, _)| *index != origin_index)
            .collect();
        let nearest = pick_next(
            boxes[origin_index],
            &others.iter().map(|(_, bounds)| *bounds).collect::<Vec<_>>(),
            direction,
        )
        .map(|index| others[index].0);
        assert_eq!(nearest, expected, "{origin_index} {direction:?}");
    }
}

#[test]
fn a_box_straight_ahead_beats_a_nearer_one_off_to_the_side() {
    let origin = build_rect(0., 0., 100., 100.);
    let box_ahead = build_rect(0., 300., 100., 100.);
    let box_aside = build_rect(400., 120., 100., 100.);

    assert_eq!(
        pick_next(origin, &[box_aside, box_ahead], Direction::Down),
        Some(1)
    );
}

#[test]
fn a_card_below_a_wide_banner_is_not_to_its_left() {
    let banner = build_rect(0., 0., 600., 100.);
    let card = build_rect(0., 140., 100., 100.);

    assert_eq!(pick_next(banner, &[card], Direction::Left), None);
    assert_eq!(pick_next(banner, &[card], Direction::Down), Some(0));
}

#[test]
fn revealing_scrolls_just_enough_and_snaps_to_the_ends() {
    let viewport = build_rect(0., 0., 500., 400.);
    let max_offset = point(px(0.), px(1000.));
    let box_below = build_rect(0., 450., 100., 100.);
    let box_above = build_rect(0., -80., 100., 100.);
    let box_inside = build_rect(0., 100., 100., 100.);
    let build_offset = |y: f32| point(px(0.), px(y));
    let cases = [
        (box_below, -200., -414.),
        (box_below, -750., -1000.),
        (box_above, -400., -256.),
        (box_above, -150., 0.),
        (box_inside, -200., -200.),
    ];
    for (target, offset, expected) in cases {
        assert_eq!(
            calculate_reveal_offset(target, viewport, build_offset(offset), max_offset),
            build_offset(expected),
            "{target:?} origin {offset}"
        );
    }
}

struct Spec {
    id: &'static str,
    bounds: Bounds<Pixels>,
    group: Option<&'static str>,
    is_side: bool,
    is_entry: bool,
}

fn build_spec(id: &'static str, bounds: Bounds<Pixels>) -> Spec {
    Spec {
        id,
        bounds,
        group: None,
        is_side: false,
        is_entry: false,
    }
}

fn register(ring: &FocusRing, specs: Vec<Spec>) {
    ring.0.borrow_mut().targets.clear();
    for spec in specs {
        ring.register(Target {
            id: spec.id.into(),
            bounds: spec.bounds,
            group: spec.group.map(Into::into),
            is_group_remembered: !spec.is_side,
            scrollers: Vec::new(),
            is_side: spec.is_side,
            is_entry: spec.is_entry,
            is_default: false,
            on_press: None,
            on_arrow: None,
            menu: None,
            on_text: None,
        });
    }
}

fn build_rail_and_cards() -> Vec<Spec> {
    let build_rail_item = |id, y, is_entry| Spec {
        is_side: true,
        is_entry,
        group: Some("rail"),
        ..build_spec(id, build_rect(0., y, 80., 60.))
    };
    let build_card = |id, x, y| Spec {
        group: Some(if y < 200. { "row-0" } else { "row-1" }),
        ..build_spec(id, build_rect(x, y, 100., 100.))
    };
    vec![
        build_rail_item("rail-home", 0., true),
        build_rail_item("rail-np", 80., false),
        build_card("a", 120., 100.),
        build_card("b", 240., 100.),
        build_card("c", 360., 100.),
        build_card("d", 120., 300.),
    ]
}

#[test]
fn the_rail_is_entered_only_by_left_and_left_only_by_right() {
    let ring = FocusRing::default();
    register(&ring, build_rail_and_cards());
    ring.focus(Some("a".into()));

    assert!(!ring.move_focus(Direction::Up));
    assert!(ring.move_focus(Direction::Left));
    assert_eq!(ring.current().as_deref(), Some("rail-home"));
    assert!(ring.move_focus(Direction::Down));
    assert_eq!(ring.current().as_deref(), Some("rail-np"));
    assert!(ring.move_focus(Direction::Right));
    assert_eq!(ring.current().as_deref(), Some("a"));
}

#[test]
fn coming_back_into_a_row_lands_on_the_card_left_there() {
    let ring = FocusRing::default();
    register(&ring, build_rail_and_cards());
    ring.focus(Some("c".into()));

    ring.move_focus(Direction::Down);
    assert_eq!(ring.current().as_deref(), Some("d"));
    ring.move_focus(Direction::Up);

    assert_eq!(ring.current().as_deref(), Some("c"));
}

#[test]
fn with_focus_lost_left_goes_to_the_rail_entry_and_other_keys_wait() {
    let ring = FocusRing::default();
    register(&ring, build_rail_and_cards());

    assert!(!ring.move_focus(Direction::Right));
    assert!(ring.move_focus(Direction::Left));
    assert_eq!(ring.current().as_deref(), Some("rail-home"));
}
