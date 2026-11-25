use gpui_kit::*;

const TOP: f32 = 4.;
const BOTTOM: f32 = 4.;
const LEFT: f32 = 4.;
const RIGHT: f32 = 2.;

fn build_zone(id: &'static str, edge: ResizeEdge, cursor: CursorStyle) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .cursor(cursor)
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            window.start_window_resize(edge);
            cx.stop_propagation();
        })
}

pub fn render_resize_edges(window: &Window) -> Option<Div> {
    if window.is_maximized() || window.is_fullscreen() {
        return None;
    }
    let sides = [
        build_zone("resize-north", ResizeEdge::Top, CursorStyle::ResizeUpDown)
            .top_0()
            .left(px(LEFT))
            .right(px(RIGHT))
            .h(px(TOP)),
        build_zone(
            "resize-south",
            ResizeEdge::Bottom,
            CursorStyle::ResizeUpDown,
        )
        .bottom_0()
        .left(px(LEFT))
        .right(px(RIGHT))
        .h(px(BOTTOM)),
        build_zone(
            "resize-west",
            ResizeEdge::Left,
            CursorStyle::ResizeLeftRight,
        )
        .left_0()
        .top(px(TOP))
        .bottom(px(BOTTOM))
        .w(px(LEFT)),
        build_zone(
            "resize-east",
            ResizeEdge::Right,
            CursorStyle::ResizeLeftRight,
        )
        .right_0()
        .top(px(TOP))
        .bottom(px(BOTTOM))
        .w(px(RIGHT)),
        build_zone(
            "resize-north-west",
            ResizeEdge::TopLeft,
            CursorStyle::ResizeUpRightDownLeft,
        )
        .top_0()
        .left_0()
        .w(px(LEFT))
        .h(px(TOP)),
        build_zone(
            "resize-north-east",
            ResizeEdge::TopRight,
            CursorStyle::ResizeUpLeftDownRight,
        )
        .top_0()
        .right_0()
        .w(px(RIGHT))
        .h(px(TOP)),
        build_zone(
            "resize-south-west",
            ResizeEdge::BottomLeft,
            CursorStyle::ResizeUpLeftDownRight,
        )
        .bottom_0()
        .left_0()
        .w(px(LEFT))
        .h(px(BOTTOM)),
        build_zone(
            "resize-south-east",
            ResizeEdge::BottomRight,
            CursorStyle::ResizeUpRightDownLeft,
        )
        .bottom_0()
        .right_0()
        .w(px(RIGHT))
        .h(px(BOTTOM)),
    ];
    Some(div().absolute().size_full().children(sides))
}
