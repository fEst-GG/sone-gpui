#[cfg(test)]
mod tests;

use std::rc::Rc;

use gpui_kit::base::ElementExt;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::{new_tooltip, DerivedTheme};
use crate::menu::AnchorBounds;

const DISABLED_OPACITY: f32 = 0.3;

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
type AnchorHandler = Rc<dyn Fn(Bounds<Pixels>, &mut Window, &mut App)>;

#[derive(Clone, Copy)]
pub enum IconTone {
    Faint,
    Muted,
    Secondary,
    Disabled,
    Custom(Rgba),
    Image,
}

#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    icon: &'static str,
    icon_size: f32,
    dimensions: Option<(f32, f32)>,
    tone: IconTone,
    hover_color: Option<Rgba>,
    has_hover_fill: bool,
    has_tint: bool,
    is_active: bool,
    is_disabled: bool,
    tooltip: Option<SharedString>,
    selector: Option<String>,
    reveal_group: Option<SharedString>,
    on_click: Option<ClickHandler>,
    on_anchor_click: Option<AnchorHandler>,
    children: Vec<AnyElement>,
}

impl IconButton {
    pub fn new(id: impl Into<ElementId>, icon: &'static str) -> Self {
        Self {
            id: id.into(),
            icon,
            icon_size: 16.,
            dimensions: None,
            tone: IconTone::Faint,
            hover_color: None,
            has_hover_fill: false,
            has_tint: true,
            is_active: false,
            is_disabled: false,
            tooltip: None,
            selector: None,
            reveal_group: None,
            on_click: None,
            on_anchor_click: None,
            children: Vec::new(),
        }
    }

    pub fn tone(mut self, tone: IconTone) -> Self {
        self.tone = tone;
        self
    }

    pub fn icon_size(mut self, icon_size: f32) -> Self {
        self.icon_size = icon_size;
        self
    }

    pub fn size(self, side: f32) -> Self {
        self.dimensions(side, side)
    }

    pub fn dimensions(mut self, width: f32, height: f32) -> Self {
        self.dimensions = Some((width, height));
        self
    }

    pub fn hover_color(mut self, color: Rgba) -> Self {
        self.hover_color = Some(color);
        self
    }

    pub fn hover_fill(mut self) -> Self {
        self.has_hover_fill = true;
        self
    }

    pub fn tint_on_hover(mut self, has_tint: bool) -> Self {
        self.has_tint = has_tint;
        self
    }

    pub fn with_active(mut self, is_active: bool) -> Self {
        self.is_active = is_active;
        self
    }

    pub fn with_disabled(mut self, is_disabled: bool) -> Self {
        self.is_disabled = is_disabled;
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn selector(mut self, selector: impl Into<String>) -> Self {
        self.selector = Some(selector.into());
        self
    }

    pub fn reveal_on_hover(mut self, group: SharedString) -> Self {
        self.reveal_group = Some(group);
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    pub fn on_anchor_click(
        mut self,
        handler: impl Fn(Bounds<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_anchor_click = Some(Rc::new(handler));
        self
    }
}

impl ParentElement for IconButton {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for IconButton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let is_image = matches!(self.tone, IconTone::Image);
        let color = match (self.is_active, self.tone) {
            (true, _) => theme.accent,
            (_, IconTone::Faint) => theme.text_faint,
            (_, IconTone::Muted) => theme.text_muted,
            (_, IconTone::Secondary) => theme.text_secondary,
            (_, IconTone::Disabled) => theme.text_disabled,
            (_, IconTone::Custom(color)) => color,
            (_, IconTone::Image) => rgb(0xffffff),
        };
        let hover_color = self.hover_color.unwrap_or(theme.text_primary);
        let has_tint = self.has_tint && !self.is_active && !self.is_disabled && !is_image;
        let hover_fill = theme.border_subtle;
        let group = SharedString::from(format!("icon-button-{}", self.id));
        let selector = self.selector.unwrap_or_else(|| self.id.to_string());
        let (width, height) = self.dimensions.unwrap_or((self.icon_size, self.icon_size));
        let anchor = AnchorBounds::default();
        let (on_click, on_anchor_click) = (self.on_click, self.on_anchor_click);
        div()
            .id(self.id)
            .debug_selector(|| selector)
            .group(group.clone())
            .relative()
            .w(px(width))
            .h(px(height))
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .rounded_full()
            .when(is_image, |this| {
                this.bg(rgba(0x00000080))
                    .hover(|style| style.bg(rgba(0x000000b3)))
            })
            .when(self.has_hover_fill && !self.is_disabled, |this| {
                this.hover(move |style| style.bg(hover_fill))
            })
            .map(|this| match self.is_disabled {
                true => this
                    .opacity(DISABLED_OPACITY)
                    .cursor(CursorStyle::OperationNotAllowed),
                false => this.cursor_pointer(),
            })
            .when_some(self.reveal_group, |this, reveal| {
                this.opacity(0.)
                    .group_hover(reveal, |style| style.opacity(1.))
            })
            .when_some(self.tooltip, |this, tooltip| {
                this.tooltip(move |window, cx| new_tooltip(tooltip.clone()).build(window, cx))
            })
            .child(
                svg()
                    .path(self.icon)
                    .size(px(self.icon_size))
                    .text_color(color)
                    .when(has_tint, |this| {
                        this.group_hover(group, move |style| style.text_color(hover_color))
                    }),
            )
            .children(self.children)
            .when(on_anchor_click.is_some(), |this| {
                this.on_prepaint({
                    let anchor = anchor.clone();
                    move |bounds, _, _| anchor.set(bounds)
                })
            })
            .when(!self.is_disabled, |this| {
                this.when_some(on_click, |this, handler| {
                    this.on_click(move |event, window, cx| handler(event, window, cx))
                })
                .when_some(on_anchor_click, |this, handler| {
                    this.on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        handler(anchor.get(), window, cx);
                    })
                })
            })
    }
}
