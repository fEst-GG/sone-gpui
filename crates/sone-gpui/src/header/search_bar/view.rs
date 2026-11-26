use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{Row, SearchBar, Step};
use crate::appearance::{render_tracked_text, DerivedTheme, TypeRole};
use crate::menu::MenuHost;
use crate::motion::spin;
use crate::window_layout::AdaptiveLayout;

const WIDE_WINDOW: f32 = 1024.;
const DROPDOWN_WIDTH: f32 = 420.;

impl Render for SearchBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        if let Some(query) = self.pending_query.take() {
            self.query = query.clone();
            self.input_text = query.clone();
            self.input
                .update(cx, |input, cx| input.set_value(query, window, cx));
        }
        let is_focused = self.input.read(cx).focus_handle(cx).is_focused(window);
        let is_full_width = AdaptiveLayout::global(cx)
            .read(cx)
            .class()
            .uses_mobile_shell();
        let width = if f32::from(window.viewport_size().width) >= WIDE_WINDOW {
            320.
        } else {
            256.
        };
        let rows = self.rows();
        let has_query = !self.query.is_empty();
        let icon_color = if is_focused {
            theme.text_primary
        } else {
            theme.text_secondary
        };
        let hover_text = theme.text_primary;
        div()
            .id("search-bar")
            .debug_selector(|| "search-bar".to_string())
            .relative()
            .map(|this| match is_full_width {
                true => this.w_full(),
                false => this.w(px(width)).max_w(px(360.)),
            })
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "down" => this.move_highlight(Step::Down, cx),
                    "up" => this.move_highlight(Step::Up, cx),
                    "escape" => {
                        this.close(cx);
                        window.blur(cx);
                    }
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .child(
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .rounded_full()
                    .bg(theme.bg_inset)
                    .child(self.field_bounds.probe())
                    .border_1()
                    .border_color(if is_focused {
                        theme.border_subtle
                    } else {
                        rgba(0x00000000)
                    })
                    .child(
                        svg()
                            .path("icons/search.svg")
                            .size(px(18.))
                            .flex_shrink_0()
                            .text_color(icon_color),
                    )
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&self.input)
                                .appearance(false)
                                .bordered(false)
                                .focus_bordered(false)
                                .px_0()
                                .py_0()
                                .h_5()
                                .text_size(px(14.))
                                .line_height(px(20.)),
                        ),
                    )
                    .when(has_query, |this| {
                        this.child(
                            div()
                                .id("search-clear")
                                .flex_shrink_0()
                                .cursor_pointer()
                                .child(
                                    svg()
                                        .path("icons/x.svg")
                                        .size(px(16.))
                                        .text_color(theme.text_faint),
                                )
                                .hover(move |style| style.text_color(hover_text))
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.clear(window, cx)),
                                ),
                        )
                    }),
            )
            .when(
                !rows.is_empty() || (self.is_open && self.is_searching && has_query),
                |this| {
                    this.child(deferred(
                        div()
                            .id("search-dropdown")
                            .debug_selector(|| "search-dropdown".to_string())
                            .on_mouse_down_out(cx.listener(
                                |this, event: &MouseDownEvent, _, cx| {
                                    let is_menu_open = MenuHost::global(cx).read(cx).is_open();
                                    if this.is_open
                                        && !is_menu_open
                                        && !this.field_bounds.contains(&event.position)
                                    {
                                        this.close(cx);
                                    }
                                },
                            ))
                            .absolute()
                            .right_0()
                            .top_full()
                            .mt_2()
                            .map(|this| match is_full_width {
                                true => this.left_0(),
                                false => this.w(px(DROPDOWN_WIDTH)),
                            })
                            .max_h(px(f32::from(window.viewport_size().height) * 0.7))
                            .overflow_y_scroll()
                            .rounded_lg()
                            .bg(theme.bg_surface)
                            .border_1()
                            .border_color(theme.border_popover)
                            .shadow_2xl()
                            .occlude()
                            .children(self.render_dropdown(rows, &theme, cx)),
                    ))
                },
            )
    }
}

impl SearchBar {
    fn render_dropdown(
        &self,
        rows: Vec<Row>,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut children = Vec::new();
        if rows.iter().any(|row| matches!(row, Row::History(_))) {
            children.push(
                div()
                    .px_3()
                    .pt_3()
                    .pb_1()
                    .text_size(px(11.))
                    .font_weight(TypeRole::LabelSmall.emphasized_weight())
                    .text_color(theme.text_faint)
                    .child(render_tracked_text("RECENT SEARCHES", 11., 0.05))
                    .into_any_element(),
            );
        }
        let text_count = rows
            .iter()
            .filter(|row| matches!(row, Row::Text(_)))
            .count();
        let hit_count = rows.iter().filter(|row| matches!(row, Row::Hit(_))).count();
        let has_divider = text_count > 0 && hit_count > 0;
        let last_index = rows.len().saturating_sub(1);
        for (index, row) in rows.iter().enumerate() {
            if index == text_count && has_divider {
                children.push(
                    div()
                        .mx_3()
                        .h(px(1.))
                        .bg(theme.border_subtle)
                        .into_any_element(),
                );
            }
            let starts_group = index == 0 && !matches!(row, Row::History(_))
                || index == text_count && hit_count > 0;
            let ends_group = index == last_index && !matches!(row, Row::History(_))
                || index + 1 == text_count && !has_divider;
            children.push(
                div()
                    .when(starts_group, |this| {
                        this.mt(px(if has_divider && index == text_count {
                            8.
                        } else {
                            4.
                        }))
                    })
                    .when(ends_group, |this| this.mb_1())
                    .child(self.render_row(
                        index,
                        row,
                        self.highlighted_index == Some(index),
                        theme,
                        cx,
                    ))
                    .into_any_element(),
            );
        }
        if self.is_searching && hit_count == 0 {
            children.push(
                div()
                    .flex()
                    .justify_center()
                    .py_6()
                    .child(spin(
                        svg()
                            .path("icons/loader-circle.svg")
                            .size(px(18.))
                            .text_color(theme.accent),
                    ))
                    .into_any_element(),
            );
        }
        children
    }
}
