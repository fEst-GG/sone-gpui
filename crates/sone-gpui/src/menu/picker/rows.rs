use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{Choice, Picker, PickerRow};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::menu::item::render_spinner;

impl Picker {
    fn render_status(&self, id: &str, theme: &DerivedTheme) -> AnyElement {
        let hover_text = theme.text_primary;
        if self.busy_id.as_deref() == Some(id) {
            return render_spinner("picker-spinner", 16., theme).into_any_element();
        }
        if self.chosen_ids.contains(id) {
            let label = if self.is_folder_picker() {
                "Moved"
            } else {
                "Added"
            };
            return div()
                .text_size(px(11.))
                .font_weight(TypeRole::LabelSmall.emphasized_weight())
                .text_color(theme.accent)
                .child(label)
                .into_any_element();
        }
        if self.is_folder_picker() {
            return Empty.into_any_element();
        }
        svg()
            .path("icons/plus.svg")
            .size(px(18.))
            .text_color(theme.text_faint)
            .group_hover("picker-row", move |style| style.text_color(hover_text))
            .into_any_element()
    }

    pub(super) fn render_compact_row(
        &self,
        index: usize,
        row: &PickerRow,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let hover_text = theme.text_primary;
        let selector = format!("picker-row-{}", row.id);
        self.render_choice(
            ("picker-row", index),
            index,
            Choice::Row(row.into()),
            theme,
            cx,
        )
        .debug_selector(|| selector)
        .justify_between()
        .px_5()
        .py_3()
        .gap_3()
        .when(self.is_folder_picker(), |this| {
            this.child(
                svg()
                    .path("icons/folder-open.svg")
                    .size(px(16.))
                    .flex_shrink_0()
                    .text_color(theme.text_faint)
                    .group_hover("picker-row", move |style| style.text_color(hover_text)),
            )
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(14.))
                .text_color(theme.text_secondary)
                .truncate()
                .group_hover("picker-row", move |style| style.text_color(hover_text))
                .child(row.title.clone()),
        )
        .child(self.render_status(&row.id, theme))
    }

    pub(super) fn render_detailed_row(
        &self,
        index: usize,
        row: &PickerRow,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let hover_text = theme.text_primary;
        let selector = format!("picker-row-{}", row.id);
        let thumbnail = div()
            .size(px(40.))
            .flex_shrink_0()
            .rounded(px(4.))
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.bg_surface_hover);
        let thumbnail = if self.is_folder_picker() {
            thumbnail.child(
                svg()
                    .path("icons/folder-open.svg")
                    .size(px(20.))
                    .text_color(theme.text_faint),
            )
        } else {
            let url = row
                .image
                .as_deref()
                .and_then(|id| to_tidal_image_url(id, 160));
            thumbnail.child(TidalImage::new(url, ImageKind::Playlist).rounded(px(4.)))
        };
        self.render_choice(
            ("picker-row", index),
            index,
            Choice::Row(row.into()),
            theme,
            cx,
        )
        .debug_selector(|| selector)
        .gap_3()
        .px_4()
        .py(px(10.))
        .child(thumbnail)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(14.))
                        .line_height(px(19.25))
                        .text_color(theme.text_secondary)
                        .truncate()
                        .group_hover("picker-row", move |style| style.text_color(hover_text))
                        .child(row.title.clone()),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(16.5))
                        .text_color(theme.text_faint)
                        .child(row.subtitle.clone()),
                ),
        )
        .child(self.render_status(&row.id, theme))
    }

    pub(super) fn render_root_row(
        &self,
        index: usize,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        self.render_choice("picker-root", index, Choice::Root, theme, cx)
            .debug_selector(|| "picker-root".into())
            .gap(px(10.))
            .px_5()
            .py_3()
            .child(
                svg()
                    .path("icons/folder-input.svg")
                    .size(px(16.))
                    .text_color(theme.text_faint),
            )
            .child(
                div()
                    .flex_1()
                    .text_size(px(14.))
                    .text_color(theme.text_secondary)
                    .child("Playlists"),
            )
            .child(self.render_status(sone_store::ROOT_FOLDER_ID, theme))
    }
}
