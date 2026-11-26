use gpui_kit::{
    div, px, size, Context, InteractiveElement, IntoElement, ParentElement, Pixels, Render, Styled,
    TestAppContext, VisualTestContext, Window,
};

use super::{EmptySize, EmptyState};
use crate::pages::test_support::{open_player, read_bounds};

struct Preview {
    build: fn() -> EmptyState,
}

impl Render for Preview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().w(px(600.)).h(px(400.)).child((self.build)())
    }
}

fn open_preview(cx: &mut TestAppContext, build: fn() -> EmptyState) -> &mut VisualTestContext {
    open_player(cx);
    let (_, cx) = cx.add_window_view(|_, _| Preview { build });
    cx.simulate_resize(size(px(800.), px(600.)));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx
}

fn height(cx: &mut VisualTestContext, selector: &str) -> Pixels {
    read_bounds(cx, selector).size.height
}

#[gpui_kit::test]
fn a_large_title_is_padded_like_a_titled_page_state(cx: &mut TestAppContext) {
    let cx = open_preview(cx, || {
        EmptyState::new("No tracks")
            .size(EmptySize::Large)
            .selector("preview-empty")
    });

    assert_eq!(height(cx, "preview-empty"), px(156.));
}

#[gpui_kit::test]
fn a_message_adds_a_line_below_the_title(cx: &mut TestAppContext) {
    let cx = open_preview(cx, || {
        EmptyState::new("No tracks")
            .size(EmptySize::Large)
            .message("Heart tracks to see them here.")
            .selector("preview-empty")
    });

    assert_eq!(height(cx, "preview-empty"), px(156. + 8. + 20.));
}

#[gpui_kit::test]
fn an_action_is_drawn_inside_the_state(cx: &mut TestAppContext) {
    let cx = open_preview(cx, || {
        EmptyState::new("No tracks")
            .size(EmptySize::Large)
            .action(
                div()
                    .id("preview-action")
                    .debug_selector(|| "preview-action".into())
                    .h(px(30.)),
            )
            .selector("preview-empty")
    });

    assert_eq!(height(cx, "preview-empty"), px(156. + 30.));
    assert_eq!(height(cx, "preview-action"), px(30.));
}

#[gpui_kit::test]
fn a_filling_state_takes_the_whole_container(cx: &mut TestAppContext) {
    let cx = open_preview(cx, || {
        EmptyState::new("Page not found")
            .size(EmptySize::Large)
            .selector("preview-empty")
            .fill()
    });

    assert_eq!(
        read_bounds(cx, "preview-empty").size,
        size(px(600.), px(400.))
    );
}
