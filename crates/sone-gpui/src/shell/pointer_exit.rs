use gpui_kit::*;

pub fn render_pointer_exit_listener() -> impl IntoElement {
    canvas(
        |_, _, _| {},
        |_, _, window, _| {
            window.on_mouse_event(|event: &MouseExitEvent, phase, window, cx| {
                let is_dragging = event.pressed_button.is_some() || cx.has_active_drag();
                if phase != DispatchPhase::Bubble || is_dragging {
                    return;
                }
                window.defer(cx, |window, cx| {
                    if cx.has_active_drag() {
                        return;
                    }
                    let offscreen_move = MouseMoveEvent {
                        position: point(px(-1.), px(-1.)),
                        pressed_button: None,
                        modifiers: window.modifiers(),
                    };
                    window.dispatch_event(offscreen_move.to_platform_input(), cx);
                });
            });
        },
    )
    .absolute()
    .size_0()
}

#[cfg(test)]
mod tests {
    use gpui_kit::base::Root;
    use gpui_kit::{
        div, point, px, size, AppContext, Context, InteractiveElement, IntoElement, Modifiers,
        MouseExitEvent, ParentElement, Render, Styled, TestAppContext, Window,
    };

    use super::render_pointer_exit_listener;

    struct Harness;

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .child(render_pointer_exit_listener())
                .child(
                    div()
                        .id("probe")
                        .debug_selector(|| "probe".into())
                        .w(px(100.))
                        .h(px(20.))
                        .hover(|style| style.h(px(60.))),
                )
        }
    }

    #[gpui_kit::test]
    fn a_pointer_leaving_the_window_ends_the_hover_style(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|window, cx| Root::new(cx.new(|_| Harness), window, cx));
        cx.simulate_resize(size(px(400.), px(300.)));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.simulate_mouse_move(point(px(50.), px(10.)), None, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(cx.debug_bounds("probe").unwrap().size.height, px(60.));

        cx.simulate_event(MouseExitEvent {
            position: point(px(50.), px(10.)),
            ..Default::default()
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));

        assert_eq!(cx.debug_bounds("probe").unwrap().size.height, px(20.));
    }
}
