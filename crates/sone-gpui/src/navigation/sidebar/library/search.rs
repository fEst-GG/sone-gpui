use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;

use super::LibraryPanel;
use crate::appearance::{new_tooltip, DerivedTheme};
use crate::library::filter_field::FilterField;

const SEARCH_HEIGHT: f32 = 32.;

impl LibraryPanel {
    pub(super) fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = match &self.search_input {
            Some(input) => input.clone(),
            None => {
                let input = cx.new(|cx| InputState::new(window, cx));
                self._search_subscription =
                    Some(cx.subscribe(&input, |this, input, event, cx| match event {
                        InputEvent::Change => {
                            this.query.text = input.read(cx).value().trim().to_string();
                            cx.notify();
                        }
                        InputEvent::Blur if this.query.text.is_empty() => {
                            this.is_search_open = false;
                            cx.notify();
                        }
                        _ => {}
                    }));
                self.search_input = Some(input.clone());
                input
            }
        };
        self.is_search_open = true;
        input.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(input) = &self.search_input {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.query.text.clear();
    }

    fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_search(window, cx);
        self.is_search_open = false;
        cx.notify();
    }

    pub(super) fn render_search(
        &self,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let hover_text = theme.text_primary;
        let hover_bg = theme.border_subtle;
        let Some(input) = self.search_input.clone().filter(|_| self.is_search_open) else {
            return div()
                .id("library-search")
                .debug_selector(|| "library-search".into())
                .size(px(SEARCH_HEIGHT))
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .text_color(theme.text_muted)
                .hover(move |style| style.text_color(hover_text).bg(hover_bg))
                .tooltip(|window, cx| new_tooltip("Search in Your Library").build(window, cx))
                .child(
                    svg()
                        .path("icons/search.svg")
                        .size(px(16.))
                        .text_color(theme.text_muted),
                )
                .on_click(cx.listener(|this, _, window, cx| this.open_search(window, cx)))
                .into_any_element();
        };
        let panel = cx.entity();
        div()
            .flex_1()
            .min_w_0()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    this.close_search(window, cx);
                    cx.stop_propagation();
                }
            }))
            .child(
                FilterField::new(&input, "Search in Your Library")
                    .name("library-search")
                    .height(SEARCH_HEIGHT)
                    .without_focus_border()
                    .on_clear({
                        let input = input.clone();
                        move |window, cx| {
                            panel.update(cx, |this, cx| {
                                this.clear_search(window, cx);
                                cx.notify();
                            });
                            input.update(cx, |input, cx| input.focus(window, cx));
                        }
                    }),
            )
            .into_any_element()
    }
}
