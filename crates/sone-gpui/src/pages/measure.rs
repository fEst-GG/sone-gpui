use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::*;

use crate::redraw::notify_after_draw;

#[derive(Clone, Default)]
pub struct MeasuredWidth(Rc<Cell<f32>>);

impl MeasuredWidth {
    pub fn get(&self) -> Option<f32> {
        Some(self.0.get()).filter(|width| *width > 0.)
    }

    pub fn probe(&self) -> impl IntoElement {
        let cell = self.0.clone();
        canvas(
            move |bounds, window, cx| {
                let width = f32::from(bounds.size.width);
                if (cell.get() - width).abs() > 0.5 {
                    cell.set(width);
                    notify_after_draw(window, cx);
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }
}

#[derive(Clone, Default)]
pub struct MeasuredBounds(Rc<Cell<Bounds<Pixels>>>);

impl MeasuredBounds {
    pub fn get(&self) -> Bounds<Pixels> {
        self.0.get()
    }

    pub fn contains(&self, position: &Point<Pixels>) -> bool {
        self.0.get().contains(position)
    }

    pub fn probe(&self) -> impl IntoElement {
        let cell = self.0.clone();
        canvas(move |bounds, _, _| cell.set(bounds), |_, _, _, _| {})
            .absolute()
            .size_full()
    }
}

#[derive(Clone, Default)]
pub struct MeasuredSize(Rc<Cell<Size<Pixels>>>);

impl MeasuredSize {
    pub fn get(&self) -> Option<Size<Pixels>> {
        let size = self.0.get();
        (size.width > px(0.) && size.height > px(0.)).then_some(size)
    }

    pub fn probe(&self) -> impl IntoElement {
        let cell = self.0.clone();
        canvas(
            move |bounds, window, cx| {
                let size = bounds.size;
                let current = cell.get();
                if (current.width - size.width).abs() > px(0.5)
                    || (current.height - size.height).abs() > px(0.5)
                {
                    cell.set(size);
                    notify_after_draw(window, cx);
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::base::Root;
    use gpui_kit::{
        div, px, size, AppContext, Context, Entity, IntoElement, ParentElement, Render,
        StyleRefinement, Styled, TestAppContext, Window,
    };

    use super::{MeasuredSize, MeasuredWidth};

    struct Panel {
        width: MeasuredWidth,
        size: MeasuredSize,
        shown_width: Option<f32>,
        shown_height: Option<f32>,
    }

    impl Render for Panel {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.shown_width = self.width.get();
            self.shown_height = self.size.get().map(|size| f32::from(size.height));
            div()
                .relative()
                .size_full()
                .child(self.width.probe())
                .child(self.size.probe())
        }
    }

    struct Harness(Entity<Panel>);

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let style = StyleRefinement::default().size_full();
            div().size_full().child(self.0.clone().cached(style))
        }
    }

    #[gpui_kit::test]
    fn a_reused_view_shows_its_new_size_without_another_redraw(cx: &mut TestAppContext) {
        let panel = cx.new(|_| Panel {
            width: MeasuredWidth::default(),
            size: MeasuredSize::default(),
            shown_width: None,
            shown_height: None,
        });
        let harness = cx.new(|_| Harness(panel.clone()));
        let (_, cx) = cx.add_window_view(|window, cx| Root::new(harness, window, cx));

        for (width, height) in [(300., 200.), (500., 400.)] {
            cx.simulate_resize(size(px(width), px(height)));
            cx.run_until_parked();
            panel.read_with(cx, |panel, _| {
                assert_eq!(panel.shown_width, Some(width));
                assert_eq!(panel.shown_height, Some(height));
            });
        }
    }
}
