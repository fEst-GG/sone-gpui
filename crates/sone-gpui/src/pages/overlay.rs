use gpui_kit::*;

pub fn render_modal(
    window: &Window,
    on_dismiss: impl Fn(&mut Window, &mut App) + 'static,
    content: impl IntoElement,
) -> impl IntoElement {
    let viewport = window.viewport_size();
    deferred(
        anchored()
            .position(point(px(0.), px(0.)))
            .anchor(Anchor::TopLeft)
            .snap_to_window()
            .child(
                div()
                    .id("modal-backdrop")
                    .w(viewport.width)
                    .h(viewport.height)
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(rgba(0x00000099))
                    .occlude()
                    .on_click(move |_, window, cx| on_dismiss(window, cx))
                    .child(
                        div()
                            .id("modal-content")
                            .on_click(|_, _, cx| cx.stop_propagation())
                            .child(content),
                    ),
            ),
    )
    .with_priority(2)
}
