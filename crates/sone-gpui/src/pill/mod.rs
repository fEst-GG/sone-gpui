use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::{DerivedTheme, TypeRole};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Pill {
    id: ElementId,
    label: SharedString,
    selector: Option<String>,
    on_click: Option<ClickHandler>,
}

impl Pill {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            selector: None,
            on_click: None,
        }
    }

    pub fn selector(mut self, selector: impl Into<String>) -> Self {
        self.selector = Some(selector.into());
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

impl RenderOnce for Pill {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let hover_background = theme.bg_inset_hover;
        div()
            .id(self.id)
            .flex_shrink_0()
            .px_6()
            .py_3()
            .rounded_lg()
            .bg(theme.bg_inset)
            .hover(move |style| style.bg(hover_background))
            .cursor_pointer()
            .whitespace_nowrap()
            .text_size(px(15.))
            .line_height(px(23.))
            .font_weight(TypeRole::LabelLarge.weight())
            .text_color(theme.text_primary)
            .when_some(self.selector, |this, selector| {
                this.debug_selector(|| selector)
            })
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
            .child(self.label)
    }
}
