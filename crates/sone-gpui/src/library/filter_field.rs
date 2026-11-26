use std::rc::Rc;

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::{new_tooltip, DerivedTheme};
use crate::library::filter_input::{render_placeholder, FILTER_HEIGHT};

type OnClear = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub(crate) struct FilterField {
    input: Entity<InputState>,
    placeholder: &'static str,
    name: &'static str,
    height: f32,
    has_focus_border: bool,
    on_clear: Option<OnClear>,
}

impl FilterField {
    pub fn new(input: &Entity<InputState>, placeholder: &'static str) -> Self {
        Self {
            input: input.clone(),
            placeholder,
            name: "filter",
            height: FILTER_HEIGHT,
            has_focus_border: true,
            on_clear: None,
        }
    }

    pub fn name(mut self, name: &'static str) -> Self {
        self.name = name;
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    pub fn without_focus_border(mut self) -> Self {
        self.has_focus_border = false;
        self
    }

    pub fn on_clear(mut self, on_clear: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_clear = Some(Rc::new(on_clear));
        self
    }
}

impl RenderOnce for FilterField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let name = self.name;
        let is_focused =
            self.has_focus_border && self.input.read(cx).focus_handle(cx).is_focused(window);
        let is_empty = self.input.read(cx).value().is_empty();
        let hover_text = theme.text_primary;
        let hover_background = theme.border_subtle;
        div()
            .h(px(self.height))
            .pl(px(13.))
            .pr(px(if self.on_clear.is_some() { 4. } else { 12. }))
            .flex()
            .items_center()
            .rounded_md()
            .border_1()
            .border_color(if is_focused {
                theme.border_subtle
            } else {
                rgba(0x00000000)
            })
            .bg(theme.bg_surface_hover.alpha(0.6))
            .child(
                svg()
                    .path("icons/search.svg")
                    .size(px(16.))
                    .flex_shrink_0()
                    .text_color(theme.text_disabled),
            )
            .child(
                div()
                    .debug_selector(move || format!("{name}-input"))
                    .ml(px(-4.))
                    .flex_1()
                    .min_w_0()
                    .text_size(px(13.))
                    .text_color(theme.text_primary)
                    .relative()
                    .child(
                        Input::new(&self.input)
                            .appearance(false)
                            .bordered(false)
                            .focus_bordered(false),
                    )
                    .when(is_empty, |this| {
                        this.child(render_placeholder(self.placeholder, &theme))
                    }),
            )
            .when_some(self.on_clear.filter(|_| !is_empty), |this, on_clear| {
                this.child(
                    div()
                        .id(SharedString::from(format!("{name}-clear")))
                        .debug_selector(move || format!("{name}-clear"))
                        .size(px(24.))
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .cursor_pointer()
                        .text_color(theme.text_muted)
                        .hover(move |style| style.text_color(hover_text).bg(hover_background))
                        .tooltip(|window, cx| new_tooltip("Clear search").build(window, cx))
                        .child(
                            svg()
                                .path("icons/x.svg")
                                .size(px(14.))
                                .text_color(theme.text_muted),
                        )
                        .on_click(move |_, window, cx| on_clear(window, cx)),
                )
            })
    }
}
