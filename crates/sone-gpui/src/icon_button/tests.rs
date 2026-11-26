use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::base::Root;
use gpui_kit::{
    div, px, size, AppContext, Bounds, Context, IntoElement, Modifiers, ParentElement, Pixels,
    Render, Styled, TestAppContext, VisualTestContext, Window,
};

use super::{IconButton, IconTone};
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::collection::test_support::open_library;

type Anchors = Rc<Cell<Option<Bounds<Pixels>>>>;

struct Harness {
    clicks: Rc<Cell<usize>>,
    anchors: Anchors,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (clicks, anchors) = (self.clicks.clone(), self.anchors.clone());
        div()
            .flex()
            .gap(px(10.))
            .child(
                IconButton::new("plain", "icons/ellipsis.svg")
                    .on_click(move |_, _, _| clicks.set(clicks.get() + 1)),
            )
            .child(
                IconButton::new("boxed", "icons/ellipsis.svg")
                    .tone(IconTone::Muted)
                    .icon_size(18.)
                    .size(30.),
            )
            .child(
                IconButton::new("anchored", "icons/ellipsis.svg")
                    .on_anchor_click(move |bounds, _, _| anchors.set(Some(bounds))),
            )
            .child(
                IconButton::new("disabled", "icons/ellipsis.svg")
                    .with_disabled(true)
                    .on_click({
                        let clicks = self.clicks.clone();
                        move |_, _, _| clicks.set(clicks.get() + 100)
                    }),
            )
    }
}

fn open(cx: &mut TestAppContext) -> (Rc<Cell<usize>>, Anchors, &mut VisualTestContext) {
    open_library(cx, |_| {});
    cx.update(|cx| apply_theme(DEFAULT_THEME, cx));
    let clicks = Rc::new(Cell::new(0));
    let anchors = Rc::new(Cell::new(None));
    let harness = Harness {
        clicks: clicks.clone(),
        anchors: anchors.clone(),
    };
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(cx.new(|_| harness), window, cx));
    cx.simulate_resize(size(px(400.), px(200.)));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    (clicks, anchors, cx)
}

#[gpui_kit::test]
fn a_button_is_as_large_as_its_icon_unless_given_a_size(cx: &mut TestAppContext) {
    let (_, _, cx) = open(cx);

    assert_eq!(
        cx.debug_bounds("plain").unwrap().size,
        size(px(16.), px(16.))
    );
    assert_eq!(
        cx.debug_bounds("boxed").unwrap().size,
        size(px(30.), px(30.))
    );
}

#[gpui_kit::test]
fn a_disabled_button_ignores_clicks(cx: &mut TestAppContext) {
    let (clicks, _, cx) = open(cx);

    for selector in ["plain", "disabled"] {
        let bounds = cx.debug_bounds(selector).unwrap();
        cx.simulate_click(bounds.center(), Modifiers::default());
    }

    assert_eq!(clicks.get(), 1);
}

#[gpui_kit::test]
fn an_anchored_click_reports_the_bounds_of_the_button(cx: &mut TestAppContext) {
    let (_, anchors, cx) = open(cx);

    let bounds = cx.debug_bounds("anchored").unwrap();
    cx.simulate_click(bounds.center(), Modifiers::default());

    assert_eq!(anchors.get(), Some(bounds));
}
