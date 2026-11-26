use gpui_kit::*;

const WINDOW_MARGIN: f32 = 8.;
const ANCHOR_GAP: f32 = 4.;

/// Must be a child of a positioned element; it opens below that element and is kept inside the window.
pub fn render_popover(corner: Anchor, content: impl IntoElement) -> impl IntoElement {
    let slot = div().absolute().top_full().mt(px(ANCHOR_GAP)).size_0();
    let slot = match corner {
        Anchor::TopRight | Anchor::BottomRight => slot.right_0(),
        _ => slot.left_0(),
    };
    slot.child(
        deferred(
            anchored()
                .anchor(corner)
                .snap_to_window_with_margin(px(WINDOW_MARGIN))
                .child(content),
        )
        .with_priority(1),
    )
}
