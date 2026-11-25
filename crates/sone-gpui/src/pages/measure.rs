use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::*;

#[derive(Clone, Default)]
pub struct MeasuredWidth(Rc<Cell<f32>>);

impl MeasuredWidth {
    pub fn get(&self) -> Option<f32> {
        Some(self.0.get()).filter(|width| *width > 0.)
    }

    pub fn probe(&self) -> impl IntoElement {
        let cell = self.0.clone();
        canvas(
            move |bounds, window, _| {
                let width = f32::from(bounds.size.width);
                if (cell.get() - width).abs() > 0.5 {
                    cell.set(width);
                    window.refresh();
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
            move |bounds, window, _| {
                let size = bounds.size;
                let current = cell.get();
                if (current.width - size.width).abs() > px(0.5)
                    || (current.height - size.height).abs() > px(0.5)
                {
                    cell.set(size);
                    window.refresh();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }
}
