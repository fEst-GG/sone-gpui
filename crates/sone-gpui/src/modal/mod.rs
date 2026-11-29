mod close_button;
#[cfg(test)]
mod tests;

use std::rc::Rc;
use std::time::Duration;

use gpui_kit::*;

use crate::animation::{Curve, Motion, TimingExt};
use crate::appearance::DerivedTheme;

pub use close_button::{CloseButton, ModalHeader};

const BACKDROP_OPACITY: f32 = 0.6;
const FADE_DURATION: Duration = Duration::from_millis(150);
const SLIDE_DURATION: Duration = Duration::from_millis(200);
const SLIDE_OFFSET: f32 = 24.;

type Handler = Rc<dyn Fn(&mut Window, &mut App)>;
type PanelStyle = Box<dyn FnOnce(Stateful<Div>) -> Stateful<Div>>;

#[derive(IntoElement)]
pub struct Modal {
    id: &'static str,
    on_dismiss: Handler,
    styles: Vec<PanelStyle>,
    children: Vec<AnyElement>,
    overlay: Option<AnyElement>,
}

impl Modal {
    pub fn new(id: &'static str, on_dismiss: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Self {
            id,
            on_dismiss: Rc::new(on_dismiss),
            styles: Vec::new(),
            children: Vec::new(),
            overlay: None,
        }
    }

    pub fn panel(mut self, style: impl FnOnce(Stateful<Div>) -> Stateful<Div> + 'static) -> Self {
        self.styles.push(Box::new(style));
        self
    }

    pub fn overlay(mut self, overlay: Option<impl IntoElement>) -> Self {
        self.overlay = overlay.map(IntoElement::into_any_element);
        self
    }
}

impl ParentElement for Modal {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Modal {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let id = self.id;
        let panel = div()
            .id((ElementId::from(id), "panel"))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded_xl()
            .border_1()
            .border_color(theme.border_subtle)
            .bg(theme.bg_elevated)
            .shadow_2xl()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation());
        let panel = self
            .styles
            .into_iter()
            .fold(panel, |panel, style| style(panel));
        let panel = panel.children(self.children).with_timing(
            (ElementId::from(id), "panel"),
            Motion::read(cx).timing(SLIDE_DURATION, Curve::Decelerate),
            |this, progress| {
                this.opacity(progress)
                    .relative()
                    .top(px(SLIDE_OFFSET * (1. - progress)))
            },
        );
        let (on_left, on_right, on_escape) = (
            self.on_dismiss.clone(),
            self.on_dismiss.clone(),
            self.on_dismiss,
        );
        div()
            .id(id)
            .debug_selector(move || id.into())
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(black().opacity(BACKDROP_OPACITY))
            .occlude()
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                cx.stop_propagation();
                on_left(window, cx);
            })
            .on_mouse_down(MouseButton::Right, move |_, window, cx| {
                cx.stop_propagation();
                on_right(window, cx);
            })
            .on_key_down(move |event, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    on_escape(window, cx);
                }
            })
            .child(panel)
            .children(self.overlay)
            .with_timing(
                (ElementId::from(id), "backdrop"),
                Motion::read(cx).timing(FADE_DURATION, Curve::Decelerate),
                |this, progress| this.opacity(progress),
            )
    }
}
