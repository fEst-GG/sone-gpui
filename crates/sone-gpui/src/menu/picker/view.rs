use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{Choice, Picker, PickerPurpose};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::library::filter_input::render_placeholder;
use crate::popup_menu::render_menu_panel;

const PICKER_WIDTH: f32 = 320.;
const PICKER_HEIGHT: f32 = 420.;
const RECENT_HEIGHT: f32 = 240.;

impl Picker {
    pub(super) fn is_folder_picker(&self) -> bool {
        matches!(self.purpose, PickerPurpose::MovePlaylist(_))
    }

    pub(super) fn render_choice(
        &self,
        id: impl Into<ElementId>,
        index: usize,
        choice: Choice,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let hover_bg = theme.hl_faint;
        let hover_text = match choice {
            Choice::Back => theme.accent,
            _ => theme.text_primary,
        };
        div()
            .id(id)
            .group("picker-row")
            .w_full()
            .flex()
            .items_center()
            .cursor_pointer()
            .hover(move |style| style.bg(hover_bg).text_color(hover_text))
            .when(self.highlighted_index == Some(index), |this| {
                this.bg(hover_bg)
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.run_choice(choice.clone(), window, cx);
            }))
    }

    fn render_search(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let hover_text = theme.text_primary;
        div()
            .mx_4()
            .mt_4()
            .mb_2()
            .px_3()
            .py(px(6.))
            .flex()
            .items_center()
            .gap_2()
            .rounded_md()
            .bg(theme.bg_inset)
            .child(
                svg()
                    .path("icons/search.svg")
                    .size(px(14.))
                    .flex_shrink_0()
                    .text_color(theme.text_faint),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(13.))
                    .child(
                        Input::new(&self.search)
                            .appearance(false)
                            .bordered(false)
                            .focus_bordered(false),
                    )
                    .when(self.query.is_empty(), |this| {
                        this.child(render_placeholder(self.placeholder, theme))
                    }),
            )
            .when(!self.query.is_empty(), |this| {
                this.child(
                    div()
                        .id("picker-clear")
                        .group("picker-clear")
                        .cursor_pointer()
                        .child(
                            svg()
                                .path("icons/x.svg")
                                .size(px(14.))
                                .text_color(theme.text_faint)
                                .group_hover("picker-clear", move |style| {
                                    style.text_color(hover_text)
                                }),
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.search
                                .update(cx, |search, cx| search.set_value("", window, cx));
                        })),
                )
            })
    }

    fn render_all(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let rows = self.list_matching_rows(cx);
        let empty_text = match (self.is_folder_picker(), self.query.is_empty()) {
            (true, true) => "No folders yet",
            (true, false) => "No folders found",
            (false, true) => "No playlists yet",
            (false, false) => "No playlists found",
        };
        let list = div()
            .id("picker-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .pb_2();
        let list = if rows.is_empty() {
            list.child(
                div()
                    .px_5()
                    .py_8()
                    .text_center()
                    .text_size(px(13.))
                    .text_color(theme.text_disabled)
                    .child(empty_text),
            )
        } else {
            let rows: Vec<Stateful<Div>> = rows
                .iter()
                .enumerate()
                .map(|(index, row)| self.render_detailed_row(index + 1, row, theme, cx))
                .collect();
            list.children(rows)
        };
        div()
            .flex()
            .flex_col()
            .min_h_0()
            .child(self.render_search(theme, cx))
            .child(
                self.render_choice("picker-back", 0, Choice::Back, theme, cx)
                    .px_5()
                    .py_2()
                    .text_size(px(12.))
                    .text_color(theme.text_primary)
                    .child("← Back"),
            )
            .child(list)
    }

    fn render_default(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let is_folder_picker = self.is_folder_picker();
        let (create_label, show_all_label) = if is_folder_picker {
            ("Create new folder", "Show all folders")
        } else {
            ("Create new playlist", "Show all playlists")
        };
        let rows = self.list_recent_rows(cx);
        let root_index = rows.len() + 2;
        let recent_rows: Vec<Stateful<Div>> = rows
            .iter()
            .enumerate()
            .map(|(index, row)| self.render_compact_row(index + 2, row, theme, cx))
            .collect();
        div()
            .flex()
            .flex_col()
            .min_h_0()
            .child(
                self.render_choice("picker-create", 0, Choice::Create, theme, cx)
                    .debug_selector(|| "picker-create".into())
                    .gap_3()
                    .px_5()
                    .py_4()
                    .child(
                        div()
                            .size(px(32.))
                            .flex_shrink_0()
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(theme.bg_inset)
                            .child(
                                svg()
                                    .path("icons/plus.svg")
                                    .size(px(18.))
                                    .text_color(theme.text_primary),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(TypeRole::TitleSmall.weight())
                            .text_color(theme.text_primary)
                            .child(create_label),
                    ),
            )
            .child(
                self.render_choice("picker-show-all", 1, Choice::ShowAll, theme, cx)
                    .debug_selector(|| "picker-show-all".into())
                    .px_5()
                    .py_3()
                    .text_size(px(14.))
                    .text_color(theme.text_muted)
                    .child(show_all_label),
            )
            .when(!recent_rows.is_empty(), |this| {
                this.child(
                    div()
                        .mt_1()
                        .px_5()
                        .pt_2()
                        .pb_1()
                        .text_size(px(11.))
                        .font_weight(TypeRole::LabelSmall.emphasized_weight())
                        .text_color(theme.text_muted)
                        .child("RECENT"),
                )
                .child(
                    div()
                        .id("picker-recent")
                        .max_h(px(RECENT_HEIGHT))
                        .overflow_y_scroll()
                        .pb_2()
                        .children(recent_rows),
                )
            })
            .when(is_folder_picker, |this| {
                this.child(
                    div()
                        .mx_4()
                        .my_1()
                        .border_t_1()
                        .border_color(theme.hl_faint),
                )
                .child(self.render_root_row(root_index, theme, cx))
            })
    }
}

impl Render for Picker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let content = if self.is_showing_all {
            self.render_all(&theme, cx)
        } else {
            self.render_default(&theme, cx)
        };
        render_menu_panel(&theme)
            .w(px(PICKER_WIDTH))
            .id("picker")
            .debug_selector(|| "picker".into())
            .track_focus(&self.focus_handle)
            .capture_key_down(cx.listener(|this, event, window, cx| {
                this.handle_key(event, window, cx);
            }))
            .max_h(px(PICKER_HEIGHT))
            .font_weight(TypeRole::BodyMedium.weight())
            .child(content)
            .when_some(self.error, |this, error| {
                this.child(
                    div()
                        .px_5()
                        .py(px(10.))
                        .bg(theme.error.alpha(0.1))
                        .border_t_1()
                        .border_color(theme.error.alpha(0.2))
                        .text_size(px(12.))
                        .text_color(theme.error)
                        .child(error),
                )
            })
    }
}
