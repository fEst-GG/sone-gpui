use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;
use tidal_client::save_for_later::{SavedItem, SavedKind};

use super::{SaveForLaterView, LOAD_MORE_DISTANCE};
use crate::appearance::{render_tracked_text, DerivedTheme, TypeRole};
use crate::chip::Chip;
use crate::empty_state::EmptyState;
use crate::pages::item_grid::{
    measure_grid_card_width, render_card_skeleton, render_grid_skeleton, GRID_GAP, SKELETON_COUNT,
};
use crate::pages::load_error::render_load_error;
use crate::pages::loading::LoadState;
use crate::pages::page::{render_page_container, render_page_root, render_titled_page};

const MORE_SKELETON_COUNT: usize = 6;

impl SaveForLaterView {
    fn render_filters(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let filters = std::iter::once(("All", None))
            .chain(SavedKind::FILTERS.map(|kind| (kind.filter_label(), Some(kind))));
        div()
            .id("save-for-later-filters")
            .flex()
            .gap(px(6.))
            .mb_6()
            .overflow_x_scroll()
            .restrict_scroll_to_axis()
            .children(filters.map(|(label, filter)| {
                Chip::new(
                    SharedString::from(format!("save-for-later-filter-{label}")),
                    label,
                )
                .large()
                .active(self.filter == filter)
                .selector(format!("save-for-later-filter-{label}"))
                .on_click(cx.listener(move |this, _, _, cx| this.set_filter(filter, cx)))
            }))
    }

    fn render_grid(
        &self,
        visible: &[&SavedItem],
        card_width: f32,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let tracks: Rc<Vec<Value>> = Rc::new(
            visible
                .iter()
                .filter(|item| item.kind == SavedKind::Track)
                .map(|item| item.raw.clone())
                .collect(),
        );
        let has_eyebrow = self.filter.is_none();
        div()
            .flex()
            .flex_wrap()
            .gap(px(GRID_GAP))
            .children(
                visible
                    .iter()
                    .map(|item| self.render_card(item, &tracks, has_eyebrow, card_width, cx)),
            )
            .when(self.is_fetching, |this| {
                this.children(
                    (0..MORE_SKELETON_COUNT).map(|_| render_card_skeleton(card_width, theme)),
                )
            })
    }

    fn should_load_more(&self, is_waiting: bool) -> bool {
        let is_idle =
            self.has_more() && !self.is_fetching && matches!(self.state, LoadState::Ready(()));
        let has_room = f32::from(self.scroll.0.max_offset().y) <= 0.;
        is_idle && (is_waiting || has_room || self.scroll.is_near_bottom(LOAD_MORE_DISTANCE))
    }
}

impl Render for SaveForLaterView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let width = self.width.get().unwrap_or(1000.);
        let present = self.list_present(cx);
        let visible = self.list_visible(&present);
        let is_ready = matches!(self.state, LoadState::Ready(()));
        let is_waiting = is_ready && visible.is_empty() && self.has_more();
        if self.should_load_more(is_waiting) {
            cx.defer_in(window, |this, _, cx| this.load_more(cx));
        }
        let is_failed = matches!(self.state, LoadState::Failed(_));
        let body = match &self.state {
            LoadState::Loading => {
                render_grid_skeleton(width, SKELETON_COUNT, &theme).into_any_element()
            }
            LoadState::Failed(error) => render_load_error(
                "Couldn't load Save for Later",
                &error.message,
                "save-for-later-retry",
                None,
                cx,
                |this, cx| this.retry(cx),
            )
            .fill()
            .into_any_element(),
            LoadState::Ready(()) if is_waiting => {
                render_grid_skeleton(width, SKELETON_COUNT, &theme).into_any_element()
            }
            LoadState::Ready(()) if present.is_empty() => EmptyState::new("Nothing saved yet")
                .message("Use Save for Later in any menu to keep something here.")
                .selector("save-for-later-empty")
                .into_any_element(),
            LoadState::Ready(()) if visible.is_empty() => {
                let label = self.filter.map_or("", SavedKind::filter_label);
                EmptyState::new(format!("No {} saved", label.to_lowercase()))
                    .selector("save-for-later-empty")
                    .into_any_element()
            }
            LoadState::Ready(()) => self
                .render_grid(&visible, measure_grid_card_width(width), &theme, cx)
                .into_any_element(),
        };
        render_titled_page(
            render_page_root(&theme),
            render_page_container().px_8().py_10(),
            div()
                .child(
                    div()
                        .mb_6()
                        .font_weight(TypeRole::HeadlineLarge.emphasized_weight())
                        .text_color(theme.text_primary)
                        .child(render_tracked_text("Save for Later", 32., -0.025)),
                )
                .child(self.render_filters(cx)),
            div()
                .relative()
                .w_full()
                .when(is_failed, |this| this.h_full())
                .child(self.width.probe())
                .child(body),
            is_failed,
        )
    }
}
