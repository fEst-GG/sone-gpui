use gpui_kit::base::Root;
use gpui_kit::{
    point, px, size, App, AppContext, Context, Entity, FocusHandle, InteractiveElement,
    IntoElement, Modifiers, MouseButton, MouseDownEvent, ParentElement, Render, Styled,
    TestAppContext, VisualTestContext, Window,
};

use super::{CloseButton, Modal, ModalHeader};
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::collection::test_support::open_library;

struct Host {
    dismissed_count: usize,
    focus_handle: FocusHandle,
}

impl Render for Host {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        window.focus(&self.focus_handle, cx);
        let host = cx.entity();
        let focus_handle = self.focus_handle.clone();
        let dismiss = move |_: &mut Window, cx: &mut App| {
            host.update(cx, |this, _| this.dismissed_count += 1)
        };
        Modal::new("test-modal", dismiss.clone())
            .panel(move |panel| {
                panel
                    .debug_selector(|| "test-panel".into())
                    .track_focus(&focus_handle)
                    .w(px(300.))
            })
            .child(ModalHeader::new(
                "Title",
                CloseButton::new("test-close", dismiss),
            ))
    }
}

fn open_host(cx: &mut TestAppContext) -> (Entity<Host>, &mut VisualTestContext) {
    open_library(cx, |_| {});
    cx.update(|cx| apply_theme(DEFAULT_THEME, cx));
    let host = cx.new(|cx| Host {
        dismissed_count: 0,
        focus_handle: cx.focus_handle(),
    });
    let view = host.clone();
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(view, window, cx));
    cx.simulate_resize(size(px(1200.), px(900.)));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    (host, cx)
}

fn count(host: &Entity<Host>, cx: &mut VisualTestContext) -> usize {
    host.read_with(cx, |host, _| host.dismissed_count)
}

#[gpui_kit::test]
fn the_backdrop_the_close_button_and_escape_dismiss_but_the_panel_does_not(
    cx: &mut TestAppContext,
) {
    let (host, cx) = open_host(cx);
    let panel = cx.debug_bounds("test-panel").unwrap().center();

    cx.simulate_click(panel, Modifiers::default());
    cx.simulate_event(MouseDownEvent {
        position: panel,
        modifiers: Modifiers::default(),
        button: MouseButton::Right,
        click_count: 1,
        first_mouse: false,
    });
    assert_eq!(count(&host, cx), 0);

    cx.simulate_click(point(px(5.), px(5.)), Modifiers::default());
    assert_eq!(count(&host, cx), 1);

    cx.simulate_event(MouseDownEvent {
        position: point(px(5.), px(5.)),
        modifiers: Modifiers::default(),
        button: MouseButton::Right,
        click_count: 1,
        first_mouse: false,
    });
    assert_eq!(count(&host, cx), 2);

    cx.simulate_keystrokes("escape");
    assert_eq!(count(&host, cx), 3);

    let close = cx.debug_bounds("test-close").unwrap().center();
    cx.simulate_click(close, Modifiers::default());
    assert_eq!(count(&host, cx), 4);
}
