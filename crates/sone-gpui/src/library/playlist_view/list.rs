use std::rc::Rc;

use gpui_kit::component::v_virtual_list;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::PlaylistView;
use crate::appearance::{render_scrollbar, DerivedTheme, TypeRole, SCROLLBAR_WIDTH};
use crate::library::filter_input::FILTER_HEIGHT;
use crate::library::track_list::{COLUMN_HEADER_HEIGHT, HEADER_HEIGHT, ROW_HEIGHT};
use crate::pages::detail_header::{
    is_scrolled_under, render_collapse_probe, HeaderMetrics, STICKY_ROW_HEIGHT,
};
use crate::pages::page::render_list_backdrop;
use crate::pages::skeleton::{render_detail_skeleton, DetailKind};

pub(super) const LEADING_ITEM_COUNT: usize = 3;

impl PlaylistView {
    pub(super) fn item_sizes(&self, cx: &App) -> Rc<Vec<Size<Pixels>>> {
        let metrics = HeaderMetrics::PLAYLIST.resolve(cx);
        let header_height = match metrics.is_stacked() {
            true => self
                .header_size
                .get()
                .map(|size| f32::from(size.height))
                .unwrap_or(metrics.measure_height(HEADER_HEIGHT, 0.)),
            false => metrics.measure_height(HEADER_HEIGHT, 0.),
        };
        let mut sizes = vec![
            size(px(0.), px(header_height)),
            size(px(0.), px(FILTER_HEIGHT + metrics.row_bottom())),
            size(
                px(0.),
                px(match metrics.is_stacked() {
                    true => 0.,
                    false => COLUMN_HEADER_HEIGHT,
                }),
            ),
        ];
        sizes.extend((0..self.row_count()).map(|_| size(px(0.), px(ROW_HEIGHT))));
        sizes.extend(
            self.recommended_item_sizes(cx)
                .into_iter()
                .map(|height| size(px(0.), height)),
        );
        Rc::new(sizes)
    }

    pub(super) fn sticky_height(&self, cx: &App) -> f32 {
        let sizes = self.item_sizes(cx);
        STICKY_ROW_HEIGHT + f32::from(sizes[1].height) + f32::from(sizes[2].height)
    }

    fn render_item(
        &self,
        item: usize,
        is_collapsed: bool,
        theme: &DerivedTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match item {
            0 => self.render_header(theme, window, cx),
            1 if is_collapsed => div().into_any_element(),
            1 => self.render_filter(cx),
            2 => self.render_column_header(theme, cx),
            item => {
                let row = item - LEADING_ITEM_COUNT;
                match row.checked_sub(self.row_count()) {
                    None => self.render_row(row, theme, cx),
                    Some(offset) => self.render_recommended_item(
                        self.resolve_recommended_item(offset),
                        theme,
                        cx,
                    ),
                }
            }
        }
    }
}

impl Render for PlaylistView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(test)]
        crate::redraw::record_render(cx);
        let theme = *DerivedTheme::global(cx);
        if self.tracks.is_empty() {
            if self.is_loading {
                return render_detail_skeleton(DetailKind::Playlist, &theme, cx).into_any_element();
            }
            if let Some(error) = &self.error {
                return self.render_failure(error, &theme, cx);
            }
        }
        let view = cx.entity();
        let sizes = self.item_sizes(cx);
        self.scroll_anchor
            .follow(&sizes, LEADING_ITEM_COUNT, self.scroll_handle.base_handle());
        let content_height = sizes.iter().map(|size| size.height).sum();
        let scroll_handle = self.scroll_handle.base_handle().clone();
        let scroll_offset = scroll_handle.offset().y;
        let pinned_top = f32::from(sizes[0].height);
        let is_collapsed = is_scrolled_under(&scroll_handle, pinned_top);
        div()
            .relative()
            .size_full()
            .child(render_list_backdrop(&theme, scroll_offset, content_height))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .bottom_0()
                    .right_0()
                    .child(
                        v_virtual_list(
                            view,
                            "playlist-tracks",
                            sizes.clone(),
                            move |this, range, window, cx| {
                                range
                                    .map(|item| {
                                        div()
                                            .pr(px(SCROLLBAR_WIDTH))
                                            .child(this.render_item(
                                                item,
                                                is_collapsed,
                                                &theme,
                                                window,
                                                cx,
                                            ))
                                            .into_any_element()
                                    })
                                    .collect()
                            },
                        )
                        .track_scroll(&self.scroll_handle)
                        .size_full(),
                    ),
            )
            .when(is_collapsed, |this| {
                this.child(self.render_sticky_header(
                    &sizes,
                    scroll_offset,
                    content_height,
                    &theme,
                    cx,
                ))
            })
            .child(render_collapse_probe(
                &scroll_handle,
                pinned_top,
                is_collapsed,
                scroll_offset,
            ))
            .child(self.smooth_scroll.render_listener())
            .child(render_scrollbar(&self.scroll_handle, &theme))
            .when_some(self.error.clone(), |this, error| {
                this.child(
                    div()
                        .absolute()
                        .bottom_4()
                        .left_8()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .bg(theme.bg_surface)
                        .text_size(px(14.))
                        .font_weight(TypeRole::BodyMedium.weight())
                        .text_color(theme.text_muted)
                        .child(error.message.clone()),
                )
            })
            .into_any_element()
    }
}
