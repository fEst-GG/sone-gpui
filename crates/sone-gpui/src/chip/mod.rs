use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::{DerivedTheme, TypeRole};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Chip {
    id: ElementId,
    label: SharedString,
    selector: Option<String>,
    is_active: bool,
    is_large: bool,
    on_click: Option<ClickHandler>,
}

impl Chip {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            selector: None,
            is_active: false,
            is_large: false,
            on_click: None,
        }
    }

    pub fn selector(mut self, selector: impl Into<String>) -> Self {
        self.selector = Some(selector.into());
        self
    }

    pub fn active(mut self, is_active: bool) -> Self {
        self.is_active = is_active;
        self
    }

    pub fn large(mut self) -> Self {
        self.is_large = true;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Chip {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let hover_background = theme.bg_inset;
        div()
            .id(self.id)
            .flex_shrink_0()
            .px(px(10.))
            .py_1()
            .rounded_full()
            .cursor_pointer()
            .whitespace_nowrap()
            .map(|this| match self.is_large {
                true => this.text_size(px(14.)).line_height(px(20.)),
                false => this.text_size(px(12.)).line_height(px(16.)),
            })
            .font_weight(TypeRole::LabelMedium.weight())
            .map(|this| {
                if self.is_active {
                    this.bg(theme.accent.alpha(0.15)).text_color(theme.accent)
                } else {
                    this.bg(theme.hl_med)
                        .text_color(theme.text_secondary)
                        .hover(move |style| style.bg(hover_background))
                }
            })
            .when_some(self.selector, |this, selector| {
                this.debug_selector(|| selector)
            })
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
            .child(self.label)
    }
}
