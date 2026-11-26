use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::{is_ring_visible, render_focus_ring, use_focus_handle};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::pages::measure::MeasuredBounds;

const LIST_MAX_HEIGHT: f32 = 160.;

#[derive(Clone, PartialEq, Eq)]
pub struct SelectOption {
    pub id: SharedString,
    pub label: SharedString,
}

type SelectHandler = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Select {
    id: &'static str,
    options: Vec<SelectOption>,
    selected: Option<SharedString>,
    placeholder: &'static str,
    on_select: SelectHandler,
}

impl Select {
    pub fn new(
        id: &'static str,
        options: Vec<SelectOption>,
        selected: Option<SharedString>,
        placeholder: &'static str,
        on_select: impl Fn(&SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id,
            options,
            selected,
            placeholder,
            on_select: Rc::new(on_select),
        }
    }
}

impl RenderOnce for Select {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let id = self.id;
        let is_open_state =
            window.use_keyed_state(SharedString::from(format!("{id}-open")), cx, |_, _| false);
        let is_open = *is_open_state.read(cx);
        let trigger_focus = use_focus_handle(id, "focus", window, cx);
        let trigger_bounds = window
            .use_keyed_state(SharedString::from(format!("{id}-bounds")), cx, |_, _| {
                MeasuredBounds::default()
            })
            .read(cx)
            .clone();
        let label = self
            .selected
            .as_ref()
            .and_then(|selected| self.options.iter().find(|option| &option.id == selected))
            .map_or_else(|| SharedString::from(self.placeholder), |o| o.label.clone());
        let is_ringed = is_ring_visible(&trigger_focus, window);
        let accent_border = theme.accent.alpha(0.5);
        let trigger_state = is_open_state.clone();
        let list_state = is_open_state.clone();
        let escape_focus = trigger_focus.clone();
        let trigger = div()
            .id(id)
            .debug_selector(move || id.to_string())
            .relative()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px(px(10.))
            .py(px(6.))
            .rounded_md()
            .bg(theme.bg_inset)
            .border_1()
            .border_color(theme.border_subtle)
            .text_size(px(12.))
            .font_weight(TypeRole::BodyMedium.weight())
            .text_color(theme.text_secondary)
            .hover(move |style| style.border_color(accent_border))
            .track_focus(&trigger_focus)
            .on_click(move |_, _, cx| {
                trigger_state.update(cx, |is_open, cx| {
                    *is_open = !*is_open;
                    cx.notify()
                })
            })
            .child(trigger_bounds.probe())
            .child(div().flex_1().min_w_0().truncate().child(label))
            .child(
                svg()
                    .path("icons/chevron-down.svg")
                    .size(px(12.))
                    .flex_shrink_0()
                    .text_color(theme.text_secondary)
                    .when(is_open, |this| {
                        this.with_transformation(Transformation::rotate(percentage(0.5)))
                    }),
            )
            .when(is_ringed, |this| {
                this.child(render_focus_ring(0., 6., &theme))
            });
        let list = div()
            .id(SharedString::from(format!("{id}-list")))
            .debug_selector(move || format!("{id}-list"))
            .absolute()
            .top_full()
            .left_0()
            .right_0()
            .mt_1()
            .py_1()
            .max_h(px(LIST_MAX_HEIGHT))
            .overflow_y_scroll()
            .rounded_md()
            .border_1()
            .border_color(theme.border_subtle)
            .bg(theme.bg_elevated)
            .shadow_xl()
            .occlude()
            .on_mouse_down_out({
                let list_state = list_state.clone();
                move |event, _, cx| {
                    if !trigger_bounds.contains(&event.position) {
                        list_state.update(cx, |is_open, cx| {
                            *is_open = false;
                            cx.notify()
                        })
                    }
                }
            })
            .children(self.options.iter().enumerate().map(|(index, option)| {
                let is_selected = self.selected.as_ref() == Some(&option.id);
                let (on_select, list_state, option) =
                    (self.on_select.clone(), list_state.clone(), option.clone());
                let hover_bg = theme.border_subtle;
                let option_id = SharedString::from(format!("{id}-option-{index}"));
                let key = option_id.clone();
                let focus = use_focus_handle(&option_id, "focus", window, cx);
                div()
                    .id(option_id)
                    .debug_selector(move || key.to_string())
                    .w_full()
                    .px(px(10.))
                    .py(px(6.))
                    .text_size(px(12.))
                    .font_weight(TypeRole::BodyMedium.weight())
                    .track_focus(&focus)
                    .map(|this| match is_selected {
                        true => this.text_color(theme.accent).bg(theme.accent.alpha(0.1)),
                        false => this
                            .text_color(theme.text_secondary)
                            .hover(move |style| style.bg(hover_bg)),
                    })
                    .child(option.label.clone())
                    .on_click(move |_, window, cx| {
                        on_select(&option.id, window, cx);
                        list_state.update(cx, |is_open, cx| {
                            *is_open = false;
                            cx.notify()
                        });
                    })
            }));
        div()
            .relative()
            .w_full()
            .on_key_down(move |event, window, cx| {
                if event.keystroke.key == "escape" && *list_state.read(cx) {
                    cx.stop_propagation();
                    list_state.update(cx, |is_open, cx| {
                        *is_open = false;
                        cx.notify()
                    });
                    window.focus(&escape_focus, cx);
                }
            })
            .child(trigger)
            .when(is_open, |this| this.child(deferred(list).with_priority(1)))
    }
}
