use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{resolve_view_labels, skeleton, LibraryAllView};
use crate::appearance::{render_tracked_text, DerivedTheme, TypeRole};
use crate::empty_state::EmptyState;
use crate::pages::load_error::render_load_error;
use crate::pages::loading::LoadState;
use crate::pages::page::{render_page_container, render_page_root};

impl Render for LibraryAllView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let (title, _, singular, plural) = resolve_view_labels(self.filter);
        let heading = self
            .folder
            .as_ref()
            .map_or_else(|| title.to_string(), |folder| folder.name.clone());
        let visible = self.grid.read(cx).len();
        let noun = if self.items.len() == 1 {
            singular
        } else {
            plural
        };
        let body = match &self.state {
            LoadState::Loading => return skeleton::render_skeleton(&theme).into_any_element(),
            LoadState::Failed(error) => render_load_error(
                "Couldn't load your library",
                &error.message,
                "retry",
                None,
                cx,
                |this, cx| this.retry(cx),
            )
            .fill()
            .into_any_element(),
            LoadState::Ready(()) if visible == 0 => {
                EmptyState::new(if self.query.trim().is_empty() {
                    format!("No {plural} yet")
                } else {
                    format!("No {plural} match your search")
                })
                .into_any_element()
            }
            LoadState::Ready(()) => self.grid.clone().into_any_element(),
        };
        let is_failed = matches!(self.state, LoadState::Failed(_));
        render_page_root(&theme)
            .when(is_failed, |this| this.h_full().flex().flex_col())
            .child(
                render_page_container()
                    .when(is_failed, |this| this.flex_1().flex().flex_col())
                    .child(
                        div()
                            .px_8()
                            .pt_10()
                            .pb_6()
                            .child(
                                div()
                                    .line_height(px(40.))
                                    .font_weight(TypeRole::HeadlineLarge.emphasized_weight())
                                    .text_color(theme.text_primary)
                                    .child(render_tracked_text(&heading, 32., -0.025)),
                            )
                            .child(
                                div()
                                    .mt_1()
                                    .flex()
                                    .items_center()
                                    .gap_3()
                                    .child(
                                        div()
                                            .text_size(px(14.))
                                            .text_color(theme.text_muted)
                                            .child(format!("{} {noun}", self.items.len())),
                                    )
                                    .child(self.sort_dropdown.clone()),
                            ),
                    )
                    .child(div().px_8().pb_6().child(self.filter_input.clone()))
                    .child(
                        div()
                            .px_8()
                            .pb_8()
                            .when(is_failed, |this| this.flex_1())
                            .child(body),
                    ),
            )
            .into_any_element()
    }
}
