use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::{new_tooltip, DerivedTheme, TypeRole};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Tab {
    id: ElementId,
    label: SharedString,
    icon: Option<&'static str>,
    selector: Option<String>,
    is_active: bool,
    is_icon_only: bool,
    on_click: Option<ClickHandler>,
}

impl Tab {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            selector: None,
            is_active: false,
            is_icon_only: false,
            on_click: None,
        }
    }

    pub fn icon(mut self, path: &'static str) -> Self {
        self.icon = Some(path);
        self
    }

    pub fn selector(mut self, selector: impl Into<String>) -> Self {
        self.selector = Some(selector.into());
        self
    }

    pub fn active(mut self, is_active: bool) -> Self {
        self.is_active = is_active;
        self
    }

    pub fn with_icon_only(mut self, is_icon_only: bool) -> Self {
        self.is_icon_only = is_icon_only;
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

impl RenderOnce for Tab {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let (background, text) = if self.is_active {
            (theme.text_primary, theme.bg_base)
        } else {
            (theme.hl_med, theme.text_secondary)
        };
        let hover_background = theme.bg_inset;
        let is_icon_only = self.is_icon_only && self.icon.is_some();
        let label = self.label;
        let tooltip = label.clone();
        div()
            .id(self.id)
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap_2()
            .px_4()
            .py_2()
            .rounded_full()
            .cursor_pointer()
            .whitespace_nowrap()
            .text_size(px(14.))
            .font_weight(TypeRole::LabelLarge.emphasized_weight())
            .bg(background)
            .text_color(text)
            .when(!self.is_active, |this| {
                this.hover(move |style| style.bg(hover_background))
            })
            .when_some(self.selector, |this, selector| {
                this.debug_selector(|| selector)
            })
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
            .when_some(self.icon, |this, path| {
                this.child(
                    svg()
                        .path(path)
                        .size(px(14.))
                        .flex_shrink_0()
                        .text_color(text),
                )
            })
            .map(|this| match is_icon_only {
                true => this
                    .tooltip(move |window, cx| new_tooltip(tooltip.clone()).build(window, cx))
                    .gap_0()
                    .child(div().w_0().overflow_hidden().child(label)),
                false => this.child(label),
            })
    }
}
