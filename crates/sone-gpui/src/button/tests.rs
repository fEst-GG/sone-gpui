use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::base::Root;
use gpui_kit::{
    div, px, size, AppContext, Context, IntoElement, Modifiers, ParentElement, Render, Styled,
    TestAppContext, VisualTestContext, Window,
};

use super::{Button, ButtonSize, ButtonVariant};
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::collection::test_support::open_library;

struct Harness {
    clicks: Rc<Cell<usize>>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let clicks = self.clicks.clone();
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                Button::new("medium", "Retry")
                    .selector("medium")
                    .on_click(move |_, _, _| clicks.set(clicks.get() + 1)),
            )
            .child(
                Button::new("large", "Play")
                    .variant(ButtonVariant::Accent)
                    .size(ButtonSize::Large)
                    .icon("icons/shuffle.svg")
                    .selector("large"),
            )
            .child(
                Button::new("small", "Sync")
                    .variant(ButtonVariant::Secondary)
                    .size(ButtonSize::Small)
                    .selector("small"),
            )
    }
}

fn open(cx: &mut TestAppContext) -> (Rc<Cell<usize>>, &mut VisualTestContext) {
    open_library(cx, |_| {});
    cx.update(|cx| apply_theme(DEFAULT_THEME, cx));
    let clicks = Rc::new(Cell::new(0));
    let harness = Harness {
        clicks: clicks.clone(),
    };
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(cx.new(|_| harness), window, cx));
    cx.simulate_resize(size(px(400.), px(300.)));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    (clicks, cx)
}

#[gpui_kit::test]
fn a_button_is_as_tall_as_its_size_class(cx: &mut TestAppContext) {
    let (_, cx) = open(cx);

    let mut height = |selector: &'static str| cx.debug_bounds(selector).unwrap().size.height;

    assert_eq!(height("large") - height("medium"), px(4.));
    assert!(height("small") < height("large"));
}

#[gpui_kit::test]
fn a_click_runs_the_handler(cx: &mut TestAppContext) {
    let (clicks, cx) = open(cx);

    let bounds = cx.debug_bounds("medium").unwrap();
    cx.simulate_click(bounds.center(), Modifiers::default());

    assert_eq!(clicks.get(), 1);
}
