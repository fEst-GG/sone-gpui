use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::DerivedTheme;

type ScrollHandler = Rc<dyn Fn(&f32, &mut Window, &mut App)>;

pub struct ScrollArrows {
    prefix: &'static str,
    index: Option<u64>,
    can_scroll_left: bool,
    can_scroll_right: bool,
    is_hidden_when_disabled: bool,
    on_scroll: ScrollHandler,
}

impl ScrollArrows {
    pub fn new(
        prefix: &'static str,
        can_scroll_left: bool,
        can_scroll_right: bool,
        on_scroll: impl Fn(&f32, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            prefix,
            index: None,
            can_scroll_left,
            can_scroll_right,
            is_hidden_when_disabled: false,
            on_scroll: Rc::new(on_scroll),
        }
    }

    pub fn with_index(mut self, index: u64) -> Self {
        self.index = Some(index);
        self
    }

    pub fn hidden_when_disabled(mut self) -> Self {
        self.is_hidden_when_disabled = true;
        self
    }

    pub(super) fn render(self, theme: &DerivedTheme) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(self.render_arrow("left", "icons/chevron-left.svg", -1., theme))
            .child(self.render_arrow("right", "icons/chevron-right.svg", 1., theme))
    }

    fn render_arrow(
        &self,
        side: &str,
        icon: &'static str,
        direction: f32,
        theme: &DerivedTheme,
    ) -> impl IntoElement {
        let name = format!("{}-{side}", self.prefix);
        let id = match self.index {
            Some(index) => ElementId::NamedInteger(name.clone().into(), index),
            None => ElementId::Name(name.clone().into()),
        };
        let is_enabled = if side == "left" {
            self.can_scroll_left
        } else {
            self.can_scroll_right
        };
        let (inset, inset_hover) = (theme.bg_inset, theme.bg_inset_hover);
        let on_scroll = self.on_scroll.clone();
        div()
            .id(id)
            .debug_selector(|| name)
            .size(px(32.))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .when(is_enabled, |this| {
                this.cursor_pointer()
                    .bg(inset)
                    .hover(move |style| style.bg(inset_hover))
                    .on_click(move |_, window, cx| on_scroll(&direction, window, cx))
            })
            .when(!is_enabled && self.is_hidden_when_disabled, |this| {
                this.opacity(0.)
            })
            .child(svg().path(icon).size(px(18.)).text_color(
                if is_enabled || self.is_hidden_when_disabled {
                    theme.text_primary
                } else {
                    theme.text_disabled
                },
            ))
    }
}
