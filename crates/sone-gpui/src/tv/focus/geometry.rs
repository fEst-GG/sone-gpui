use gpui_kit::{point, px, Bounds, Pixels, Point};

const SIDEWAYS_WEIGHT: f32 = 3.;
const REVEAL_MARGIN_PX: f32 = 64.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

pub fn pick_next(
    origin: Bounds<Pixels>,
    candidates: &[Bounds<Pixels>],
    direction: Direction,
) -> Option<usize> {
    let mut best_match: Option<(usize, f32)> = None;
    for (index, candidate) in candidates.iter().enumerate() {
        let Some(score) = score(origin, *candidate, direction) else {
            continue;
        };
        if best_match.is_none_or(|(_, best_score)| score < best_score) {
            best_match = Some((index, score));
        }
    }
    best_match.map(|(index, _)| index)
}

fn score(origin: Bounds<Pixels>, candidate: Bounds<Pixels>, direction: Direction) -> Option<f32> {
    let center = candidate.center();
    let (forward, sideways) = match direction {
        Direction::Right => {
            if center.x <= origin.right() || candidate.left() <= origin.left() {
                return None;
            }
            (
                candidate.left() - origin.right(),
                measure_gap(origin, candidate, Axis::Vertical),
            )
        }
        Direction::Left => {
            if center.x >= origin.left() || candidate.right() >= origin.right() {
                return None;
            }
            (
                origin.left() - candidate.right(),
                measure_gap(origin, candidate, Axis::Vertical),
            )
        }
        Direction::Down => {
            if center.y <= origin.bottom() || candidate.top() <= origin.top() {
                return None;
            }
            (
                candidate.top() - origin.bottom(),
                measure_gap(origin, candidate, Axis::Horizontal),
            )
        }
        Direction::Up => {
            if center.y >= origin.top() || candidate.bottom() >= origin.bottom() {
                return None;
            }
            (
                origin.top() - candidate.bottom(),
                measure_gap(origin, candidate, Axis::Horizontal),
            )
        }
    };
    Some(f32::from(forward).max(0.) + sideways * SIDEWAYS_WEIGHT)
}

enum Axis {
    Horizontal,
    Vertical,
}

fn measure_gap(first: Bounds<Pixels>, second: Bounds<Pixels>, axis: Axis) -> f32 {
    let (first_start, first_end, first_center, second_start, second_end, second_center) = match axis
    {
        Axis::Horizontal => (
            first.left(),
            first.right(),
            first.center().x,
            second.left(),
            second.right(),
            second.center().x,
        ),
        Axis::Vertical => (
            first.top(),
            first.bottom(),
            first.center().y,
            second.top(),
            second.bottom(),
            second.center().y,
        ),
    };
    if second_start < first_end && second_end > first_start {
        return 0.;
    }
    f32::from(first_center - second_center).abs()
}

pub fn is_beside(origin: Bounds<Pixels>, candidate: Bounds<Pixels>, direction: Direction) -> bool {
    let axis = match direction {
        Direction::Up | Direction::Down => Axis::Horizontal,
        Direction::Left | Direction::Right => Axis::Vertical,
    };
    measure_gap(origin, candidate, axis) == 0.
}

pub fn calculate_reveal_offset(
    target: Bounds<Pixels>,
    viewport: Bounds<Pixels>,
    offset: Point<Pixels>,
    max_offset: Point<Pixels>,
) -> Point<Pixels> {
    let x = calculate_axis_offset(
        (target.left(), target.right()),
        (viewport.left(), viewport.right()),
        offset.x,
        max_offset.x,
    );
    let y = calculate_axis_offset(
        (target.top(), target.bottom()),
        (viewport.top(), viewport.bottom()),
        offset.y,
        max_offset.y,
    );
    point(x, y)
}

fn calculate_axis_offset(
    (start, end): (Pixels, Pixels),
    (view_start, view_end): (Pixels, Pixels),
    offset: Pixels,
    max_offset: Pixels,
) -> Pixels {
    let [start, end, view_start, view_end, offset, max_offset] =
        [start, end, view_start, view_end, offset, max_offset].map(f32::from);
    let new_offset = if start < view_start + REVEAL_MARGIN_PX {
        let new_offset = offset + (view_start + REVEAL_MARGIN_PX - start);
        if new_offset > -REVEAL_MARGIN_PX {
            0.
        } else {
            new_offset
        }
    } else if end > view_end - REVEAL_MARGIN_PX {
        let new_offset = offset - (end - (view_end - REVEAL_MARGIN_PX));
        if new_offset < REVEAL_MARGIN_PX - max_offset {
            -max_offset
        } else {
            new_offset
        }
    } else {
        offset
    };
    px(new_offset.clamp(-max_offset, 0.))
}
