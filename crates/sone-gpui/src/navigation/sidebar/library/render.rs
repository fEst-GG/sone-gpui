use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::super::view::EDGE_WIDTH;
use super::query::{LibraryQuery, Owner};
use super::LibraryPanel;
use crate::appearance::{new_tooltip, render_scrollbar, DerivedTheme};
use crate::chip::Chip;
use crate::menu::{MenuAnchor, MenuHost, MenuTarget};
use crate::navigation::sidebar::SidebarMode;
use crate::navigation::{AppView, LibraryFilter, ViewSelected};

const MIN_COMPACT_LIST_HEIGHT: f32 = 120.;

pub(in crate::navigation::sidebar) fn open_menu_on_press(
    target: MenuTarget,
) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) {
    move |event, window, cx| {
        cx.stop_propagation();
        MenuHost::open(
            target.clone(),
            MenuAnchor::Cursor(event.position),
            window,
            cx,
        );
    }
}

pub(super) fn render_list() -> Div {
    div().flex().flex_col().gap(px(1.))
}

impl LibraryPanel {
    pub(super) fn select(&mut self, view: AppView, cx: &mut Context<Self>) {
        cx.emit(ViewSelected(view));
    }

    fn render_chip(&self, label: &'static str, is_active: bool) -> Chip {
        let id = format!("library-chip-{}", label.to_lowercase());
        Chip::new(SharedString::from(id.clone()), label)
            .active(is_active)
            .selector(id)
    }

    fn render_chips(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Stateful<Div> {
        let hover_bg = theme.bg_inset;
        let query = &self.query;
        let clear = div()
            .id("library-chip-clear")
            .debug_selector(|| "library-chip-clear".into())
            .size(px(24.))
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(theme.hl_med)
            .text_color(theme.text_secondary)
            .cursor_pointer()
            .hover(move |style| style.bg(hover_bg))
            .tooltip(|window, cx| new_tooltip("Clear filters").build(window, cx))
            .child(
                svg()
                    .path("icons/x.svg")
                    .size(px(14.))
                    .text_color(theme.text_secondary),
            )
            .on_click(
                cx.listener(|this, _, _, cx| this.change_query(LibraryQuery::clear_chips, cx)),
            );
        let kinds = LibraryFilter::ALL
            .into_iter()
            .filter(|filter| query.kind.is_none() || query.kind == Some(*filter))
            .map(|filter| {
                let is_active = query.kind == Some(filter);
                self.render_chip(filter.label(), is_active)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change_query(|query| query.toggle_kind(filter), cx)
                    }))
            });
        let owners = Owner::ALL
            .into_iter()
            .filter(|_| query.kind == Some(LibraryFilter::Playlists))
            .filter(|owner| query.owner.is_none() || query.owner == Some(*owner))
            .map(|owner| {
                let is_active = query.owner == Some(owner);
                self.render_chip(owner.label(), is_active)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change_query(|query| query.toggle_owner(owner), cx)
                    }))
            });
        let downloaded =
            self.render_chip("Downloaded", query.is_downloaded_only)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.change_query(LibraryQuery::toggle_downloaded, cx)
                }));
        div()
            .id("library-chips")
            .debug_selector(|| "library-chips".into())
            .px_2()
            .pb_2()
            .flex()
            .items_center()
            .gap(px(6.))
            .map(|this| match self.is_compact {
                true => this
                    .overflow_x_scroll()
                    .restrict_scroll_to_axis()
                    .track_scroll(&self.chips_scroll)
                    .on_scroll(cx.listener(Self::scroll_chips_sideways)),
                false => this.flex_wrap(),
            })
            .when(query.has_chips(), |this| this.child(clear))
            .children(kinds)
            .children(owners)
            .child(downloaded)
    }

    fn scroll_chips_sideways(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let delta = event.delta.pixel_delta(window.line_height());
        if delta.y.abs() <= delta.x.abs() {
            return;
        }
        let offset = self.chips_scroll.offset();
        let x = (offset.x + delta.y).clamp(-self.chips_scroll.max_offset().x, px(0.));
        if x == offset.x {
            return;
        }
        self.chips_scroll.set_offset(point(x, offset.y));
        cx.stop_propagation();
        cx.notify();
    }

    fn render_tools(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        div()
            .px_2()
            .pb_2()
            .flex()
            .items_center()
            .gap(px(4.))
            .child(self.render_search(theme, cx))
            .when(!self.is_search_open, |this| this.child(div().flex_1()))
            .child(self.render_picker(theme, cx))
    }
}

impl Render for LibraryPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(test)]
        crate::redraw::record_render(cx);
        let window_width = f32::from(window.viewport_size().width);
        let theme = *DerivedTheme::global(cx);
        self.refresh_folder_path(cx);
        let entries = self.listing(cx);
        div()
            .flex()
            .flex_col()
            .map(|this| match self.is_compact {
                true => this.w_full().flex_grow(1.).flex_shrink_0(),
                false => this.size_full().min_h_0(),
            })
            .child(self.render_header(&theme, cx))
            .when(!self.is_collapsed(), |this| {
                this.when(self.current_folder().is_none(), |this| {
                    this.child(self.render_chips(&theme, cx))
                })
                .child(self.render_tools(&theme, cx))
            })
            .child(
                div()
                    .relative()
                    .map(|this| match self.is_compact {
                        true => this
                            .flex_grow(1.)
                            .flex_shrink_0()
                            .flex_basis(px(MIN_COMPACT_LIST_HEIGHT))
                            .min_h_0()
                            .overflow_hidden(),
                        false => this.flex_1().min_h_0(),
                    })
                    .child(self.render_library_list(&entries, window_width, &theme, cx))
                    .child(self.list_width.probe())
                    .child(self.smooth_scroll.render_listener())
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left_0()
                            .right(px(
                                match self.can_resize && self.mode != SidebarMode::Fullscreen {
                                    true => EDGE_WIDTH,
                                    false => 0.,
                                },
                            ))
                            .child(
                                render_scrollbar(&self.scroll_handle, &theme)
                                    .viewport_from_layout(),
                            ),
                    ),
            )
    }
}
