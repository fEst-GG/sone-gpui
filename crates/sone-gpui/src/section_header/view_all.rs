use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::{render_tracked_line, DerivedTheme, TypeRole};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ViewAllStyle {
    Uppercase,
    Padded,
    Plain,
}

pub struct ViewAll {
    id: ElementId,
    selector: Option<String>,
    style: ViewAllStyle,
    is_before_arrows: bool,
    on_click: ClickHandler,
}

impl ViewAll {
    pub fn new(
        id: impl Into<ElementId>,
        style: ViewAllStyle,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            selector: None,
            style,
            is_before_arrows: false,
            on_click: Rc::new(on_click),
        }
    }

    pub fn selector(mut self, selector: impl Into<String>) -> Self {
        self.selector = Some(selector.into());
        self
    }

    pub fn before_arrows(mut self) -> Self {
        self.is_before_arrows = true;
        self
    }

    pub(super) fn is_before_arrows(&self) -> bool {
        self.is_before_arrows
    }

    pub(super) fn render(self, has_arrows: bool, theme: &DerivedTheme) -> impl IntoElement {
        let hover_text = theme.text_primary;
        let on_click = self.on_click;
        let size = if self.style == ViewAllStyle::Plain {
            14.
        } else {
            13.
        };
        let base = div()
            .id(self.id)
            .text_size(px(size))
            .font_weight(TypeRole::LabelLarge.emphasized_weight())
            .text_color(theme.text_muted)
            .cursor_pointer()
            .hover(move |style| style.text_color(hover_text))
            .on_click(move |event, window, cx| on_click(event, window, cx))
            .when(has_arrows, |this| {
                if self.is_before_arrows {
                    this.mr_2()
                } else {
                    this.ml_2()
                }
            })
            .when_some(self.selector, |this, selector| {
                this.debug_selector(|| selector)
            });
        match self.style {
            ViewAllStyle::Uppercase => base.child(render_tracked_line("VIEW ALL", size, 0.05)),
            ViewAllStyle::Padded => base.px_3().py(px(6.)).child("View all"),
            ViewAllStyle::Plain => base.child("View all"),
        }
    }
}
