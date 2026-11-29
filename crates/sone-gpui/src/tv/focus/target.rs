use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{ArrowHandler, Direction, FocusRing, PressHandler, Target, TextEdit, TextHandler};
use crate::appearance::DerivedTheme;
use crate::menu::MenuTarget;

const RING_WIDTH_PX: f32 = 3.;
const RING_GAP_PX: f32 = 3.;

#[derive(IntoElement)]
pub struct FocusTarget {
    ring: FocusRing,
    id: SharedString,
    group: Option<SharedString>,
    is_group_remembered: bool,
    scrollers: Vec<ScrollHandle>,
    is_side: bool,
    is_entry: bool,
    is_default: bool,
    radius: Pixels,
    on_press: Option<PressHandler>,
    on_arrow: Option<ArrowHandler>,
    menu: Option<MenuTarget>,
    on_text: Option<TextHandler>,
    child: AnyElement,
}

impl FocusTarget {
    pub fn new(ring: &FocusRing, id: impl Into<SharedString>, child: impl IntoElement) -> Self {
        Self {
            ring: ring.clone(),
            id: id.into(),
            group: None,
            is_group_remembered: false,
            scrollers: Vec::new(),
            is_side: false,
            is_entry: false,
            is_default: false,
            radius: px(8.),
            on_press: None,
            on_arrow: None,
            menu: None,
            on_text: None,
            child: child.into_any_element(),
        }
    }

    pub fn group(mut self, group: impl Into<SharedString>) -> Self {
        self.group = Some(group.into());
        self
    }

    pub fn with_group_memory(mut self) -> Self {
        self.is_group_remembered = true;
        self
    }

    pub fn on_text(mut self, handler: impl Fn(TextEdit, &mut App) -> bool + 'static) -> Self {
        self.on_text = Some(Rc::new(handler));
        self
    }

    pub fn menu(mut self, menu: Option<MenuTarget>) -> Self {
        self.menu = menu;
        self
    }

    pub fn scroller(mut self, handle: &ScrollHandle) -> Self {
        self.scrollers.push(handle.clone());
        self
    }

    pub fn with_side(mut self) -> Self {
        self.is_side = true;
        self
    }

    pub fn with_entry(mut self, is_entry: bool) -> Self {
        self.is_entry = is_entry;
        self
    }

    pub fn with_default(mut self, is_default: bool) -> Self {
        self.is_default = is_default;
        self
    }

    pub fn rounded(mut self, radius: Pixels) -> Self {
        self.radius = radius;
        self
    }

    pub fn on_press(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(handler));
        self
    }

    pub fn on_arrow(
        mut self,
        handler: impl Fn(Direction, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.on_arrow = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for FocusTarget {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let accent = DerivedTheme::global(cx).accent;
        let is_current = self.ring.is_current(&self.id);
        let selector = self.id.to_string();
        let click_ring = self.ring.clone();
        let click_id = self.id.clone();
        let click_handler = self.on_press.clone();
        let Self {
            ring,
            id,
            group,
            is_group_remembered,
            scrollers,
            is_side,
            is_entry,
            is_default,
            radius,
            on_press,
            on_arrow,
            menu,
            on_text,
            child,
        } = self;
        let probe = canvas(
            move |bounds, _, _| {
                ring.register(Target {
                    id,
                    bounds,
                    group,
                    is_group_remembered,
                    scrollers,
                    is_side,
                    is_entry,
                    is_default,
                    on_press,
                    on_arrow,
                    menu,
                    on_text,
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        div()
            .id(click_id.clone())
            .debug_selector(move || selector)
            .relative()
            .rounded(radius)
            .child(child)
            .child(probe)
            .when(is_current, |this| {
                this.child(
                    div()
                        .debug_selector(|| "tv-focus-ring".into())
                        .absolute()
                        .top(px(-RING_GAP_PX))
                        .bottom(px(-RING_GAP_PX))
                        .left(px(-RING_GAP_PX))
                        .right(px(-RING_GAP_PX))
                        .rounded(radius + px(RING_GAP_PX))
                        .border(px(RING_WIDTH_PX))
                        .border_color(accent),
                )
            })
            .on_click(move |_, window, cx| {
                click_ring.focus(Some(click_id.clone()));
                if let Some(handler) = &click_handler {
                    handler(window, cx);
                }
                window.refresh();
            })
    }
}
