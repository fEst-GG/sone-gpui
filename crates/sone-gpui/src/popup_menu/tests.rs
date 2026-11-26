use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::base::Root;
use gpui_kit::{
    px, size, AppContext, Context, IntoElement, Modifiers, ParentElement, Render, Styled,
    TestAppContext, VisualTestContext, Window,
};

use super::{render_menu_panel, MenuRow, RowSize};
use crate::appearance::{apply_theme, DerivedTheme, DEFAULT_THEME};
use crate::collection::test_support::open_library;

struct Harness {
    clicks: Rc<Cell<usize>>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let clicks = self.clicks.clone();
        render_menu_panel(&theme)
            .w(px(200.))
            .child(
                MenuRow::new("regular", "Regular")
                    .selector("regular")
                    .icon("icons/settings.svg")
                    .accessory("x")
                    .on_click(move |_, _, _| clicks.set(clicks.get() + 1)),
            )
            .child(
                MenuRow::new("compact", "Compact")
                    .selector("compact")
                    .size(RowSize::Compact),
            )
            .child(
                MenuRow::new("disabled", "Disabled")
                    .selector("disabled")
                    .with_disabled(true)
                    .on_click({
                        let clicks = self.clicks.clone();
                        move |_, _, _| clicks.set(clicks.get() + 100)
                    }),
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
    cx.simulate_resize(size(px(400.), px(400.)));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    (clicks, cx)
}

#[gpui_kit::test]
fn a_row_is_as_tall_as_its_size_class(cx: &mut TestAppContext) {
    let (_, cx) = open(cx);

    let mut height =
        |selector: &'static str| f32::from(cx.debug_bounds(selector).unwrap().size.height);

    assert_eq!(height("regular"), 41.);
    assert_eq!(height("compact"), 30.);
}

#[gpui_kit::test]
fn a_row_runs_its_click_handler_unless_it_is_disabled(cx: &mut TestAppContext) {
    let (clicks, cx) = open(cx);

    for selector in ["regular", "disabled"] {
        let bounds = cx.debug_bounds(selector).unwrap();
        cx.simulate_click(bounds.center(), Modifiers::default());
    }

    assert_eq!(clicks.get(), 1);
}
