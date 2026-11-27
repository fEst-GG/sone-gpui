use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::sticky_header::FILTER_ROW_HEIGHT;
use super::{resolve_view_labels, skeleton, LibraryAllView};
use crate::appearance::{render_tracked_text, DerivedTheme, TypeRole};
use crate::empty_state::EmptyState;
use crate::pages::detail_header::{is_scrolled_under, render_collapse_probe};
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
        let header_height = self
            .header_size
            .get()
            .map(|size| f32::from(size.height))
            .filter(|_| matches!(self.state, LoadState::Ready(())));
        let is_collapsed =
            header_height.is_some_and(|height| is_scrolled_under(&self.scroll.0, height));
        let sort_slot = match (is_collapsed, self.sort_size.get()) {
            (true, Some(size)) => div().w(size.width).h(size.height),
            (true, None) => div(),
            (false, _) => div()
                .relative()
                .child(self.sort_dropdown.clone())
                .child(self.sort_size.probe()),
        };
        let title_block = div()
            .relative()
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
                    .child(sort_slot),
            )
            .child(self.header_size.probe());
        let filter_row = match is_collapsed {
            true => div().h(px(FILTER_ROW_HEIGHT)),
            false => div().px_8().pb_6().child(self.filter_input.clone()),
        };
        render_page_root(&theme)
            .relative()
            .when(is_failed, |this| this.h_full().flex().flex_col())
            .child(
                render_page_container()
                    .when(is_failed, |this| this.flex_1().flex().flex_col())
                    .child(title_block)
                    .child(filter_row)
                    .child(
                        div()
                            .px_8()
                            .pb_8()
                            .when(is_failed, |this| this.flex_1())
                            .child(body),
                    ),
            )
            .when_some(header_height.filter(|_| is_collapsed), |this, _| {
                this.child(self.render_sticky_header(&heading, &theme))
            })
            .children(header_height.map(|height| {
                render_collapse_probe(
                    &self.scroll.0,
                    height,
                    is_collapsed,
                    self.scroll.0.offset().y,
                )
            }))
            .into_any_element()
    }
}
