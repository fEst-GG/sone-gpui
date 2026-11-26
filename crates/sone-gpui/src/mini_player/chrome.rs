use gpui_kit::*;

use super::colors::VibrantColors;
use super::geometry::{Tier, SHADOW_PADDING};
use super::view::MiniView;
use super::MiniPlayer;

const DRAG_DOT: f32 = 3.;
const DRAG_GAP: f32 = 2.;
pub(super) const DRAG_STRIP: f32 = 16.;
pub(super) const NARROW_DRAG_STRIP: f32 = 20.;
const GRIP_MAX_OPACITY: f32 = 0.6;
const CLOSE_HOVER_COLOR: u32 = 0xef4444ff;

fn render_dots(columns: usize, color: Rgba) -> Div {
    let dot = || div().size(px(DRAG_DOT)).rounded_full().bg(color);
    let row = || div().flex().gap(px(DRAG_GAP));
    let rows = 6 / columns;
    div()
        .flex()
        .flex_col()
        .gap(px(DRAG_GAP))
        .children((0..rows).map(|_| row().children((0..columns).map(|_| dot()))))
}

impl MiniView {
    pub(super) fn render_drag_handle(&self, tier: Tier, opacity: f32) -> impl IntoElement {
        let color = rgba(0xffffff80);
        let handle = div()
            .id("mini-drag")
            .debug_selector(|| "mini-drag".to_string())
            .absolute()
            .occlude()
            .top_0()
            .left_0()
            .flex()
            .items_center()
            .justify_center()
            .opacity(opacity)
            .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move());
        match tier {
            Tier::Narrow => handle
                .bottom_0()
                .w(px(NARROW_DRAG_STRIP))
                .child(render_dots(2, color)),
            _ => handle
                .right_0()
                .h(px(DRAG_STRIP))
                .child(render_dots(3, color)),
        }
    }

    pub(super) fn render_close_button(
        &self,
        colors: &VibrantColors,
        opacity: f32,
    ) -> impl IntoElement {
        div()
            .id("mini-close")
            .debug_selector(|| "mini-close".to_string())
            .group("mini-close")
            .absolute()
            .occlude()
            .top_0()
            .right_0()
            .size(px(16.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .opacity(opacity)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(|_, _, cx| MiniPlayer::global(cx).update(cx, |mini, cx| mini.close(cx)))
            .child(
                svg()
                    .path("icons/x.svg")
                    .size(px(12.))
                    .text_color(colors.text_primary)
                    .group_hover("mini-close", |style| {
                        style.text_color(rgba(CLOSE_HOVER_COLOR))
                    }),
            )
    }

    pub(super) fn render_resize_grip(
        &self,
        colors: &VibrantColors,
        opacity: f32,
    ) -> impl IntoElement {
        div()
            .id("mini-grip")
            .debug_selector(|| "mini-grip".to_string())
            .absolute()
            .occlude()
            .bottom(px(2.))
            .right(px(2.))
            .size(px(12.))
            .cursor(CursorStyle::ResizeUpLeftDownRight)
            .opacity(opacity * GRIP_MAX_OPACITY)
            .on_mouse_down(MouseButton::Left, |_, window, _| {
                window.start_window_resize(ResizeEdge::BottomRight)
            })
            .child(
                svg()
                    .path("icons/resize-grip.svg")
                    .size(px(12.))
                    .text_color(colors.text_secondary),
            )
    }
}

fn render_zone(id: &'static str, edge: ResizeEdge, cursor: CursorStyle) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .cursor(cursor)
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            window.start_window_resize(edge);
            cx.stop_propagation();
        })
}

pub(super) fn render_edges() -> impl IntoElement {
    let edge = px(SHADOW_PADDING);
    let zones = [
        render_zone("mini-north", ResizeEdge::Top, CursorStyle::ResizeUpDown)
            .top_0()
            .left(edge)
            .right(edge)
            .h(edge),
        render_zone("mini-south", ResizeEdge::Bottom, CursorStyle::ResizeUpDown)
            .bottom_0()
            .left(edge)
            .right(edge)
            .h(edge),
        render_zone("mini-west", ResizeEdge::Left, CursorStyle::ResizeLeftRight)
            .left_0()
            .top(edge)
            .bottom(edge)
            .w(edge),
        render_zone("mini-east", ResizeEdge::Right, CursorStyle::ResizeLeftRight)
            .right_0()
            .top(edge)
            .bottom(edge)
            .w(edge),
        render_zone(
            "mini-north-west",
            ResizeEdge::TopLeft,
            CursorStyle::ResizeUpLeftDownRight,
        )
        .top_0()
        .left_0()
        .size(edge),
        render_zone(
            "mini-north-east",
            ResizeEdge::TopRight,
            CursorStyle::ResizeUpRightDownLeft,
        )
        .top_0()
        .right_0()
        .size(edge),
        render_zone(
            "mini-south-west",
            ResizeEdge::BottomLeft,
            CursorStyle::ResizeUpRightDownLeft,
        )
        .bottom_0()
        .left_0()
        .size(edge),
        render_zone(
            "mini-south-east",
            ResizeEdge::BottomRight,
            CursorStyle::ResizeUpLeftDownRight,
        )
        .bottom_0()
        .right_0()
        .size(edge),
    ];
    div().absolute().size_full().children(zones)
}

pub(super) fn build_shadows(is_embedded: bool) -> Vec<BoxShadow> {
    match is_embedded {
        true => Vec::new(),
        false => vec![
            build_shadow(2., 4., 8., 0.4),
            build_shadow(1., 3., 9., 0.25),
            build_shadow(1., 1., 2., 0.15),
        ],
    }
}

fn build_shadow(x: f32, y: f32, blur: f32, alpha: f32) -> BoxShadow {
    BoxShadow {
        color: hsla(0., 0., 0., alpha),
        offset: point(px(x), px(y)),
        blur_radius: px(blur),
        spread_radius: px(0.),
        inset: false,
    }
}

pub(super) fn render_error(message: SharedString) -> impl IntoElement {
    div()
        .debug_selector(|| "mini-error".to_string())
        .absolute()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .max_w(relative(0.9))
                .px_3()
                .py(px(6.))
                .rounded_md()
                .bg(rgba(0x7f1d1db3))
                .text_color(rgb(0xffffff))
                .text_size(px(11.))
                .line_height(px(16.5))
                .truncate()
                .child(message),
        )
}
