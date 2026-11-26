use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::query::{LibraryQuery, Owner};
use super::{CollapseRequested, LibraryPanel};
use crate::appearance::{new_tooltip, render_scrollbar, DerivedTheme, TypeRole};
use crate::menu::{MenuAnchor, MenuHost, MenuTarget};
use crate::navigation::{AppView, LibraryFilter, ViewSelected};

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

    fn render_chip(
        &self,
        label: &'static str,
        is_active: bool,
        theme: &DerivedTheme,
    ) -> Stateful<Div> {
        let hover_bg = theme.bg_inset;
        let id = SharedString::from(format!("library-chip-{}", label.to_lowercase()));
        let selector = id.to_string();
        div()
            .id(id)
            .debug_selector(move || selector)
            .px(px(10.))
            .py_1()
            .rounded_full()
            .text_size(px(12.))
            .line_height(px(16.))
            .font_weight(TypeRole::LabelMedium.weight())
            .whitespace_nowrap()
            .cursor_pointer()
            .map(|this| match is_active {
                true => this.bg(theme.accent.alpha(0.15)).text_color(theme.accent),
                false => this
                    .bg(theme.hl_med)
                    .text_color(theme.text_secondary)
                    .hover(move |style| style.bg(hover_bg)),
            })
            .child(label)
    }

    fn render_chips(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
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
            .child(svg().path("icons/x.svg").size(px(14.)))
            .on_click(
                cx.listener(|this, _, _, cx| this.change_query(LibraryQuery::clear_chips, cx)),
            );
        let kinds = LibraryFilter::ALL
            .into_iter()
            .filter(|filter| query.kind.is_none() || query.kind == Some(*filter))
            .map(|filter| {
                let is_active = query.kind == Some(filter);
                self.render_chip(filter.label(), is_active, theme)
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
                self.render_chip(owner.label(), is_active, theme)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change_query(|query| query.toggle_owner(owner), cx)
                    }))
            });
        let downloaded =
            self.render_chip("Downloaded", query.is_downloaded_only, theme)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.change_query(LibraryQuery::toggle_downloaded, cx)
                }));
        div()
            .px_2()
            .pb_2()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .when(query.has_chips(), |this| this.child(clear))
            .children(kinds)
            .children(owners)
            .child(downloaded)
    }

    fn render_tools(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        div()
            .px_2()
            .pb_2()
            .flex()
            .items_center()
            .gap(px(4.))
            .child(self.render_search(theme, cx))
            .child(self.render_picker(theme, cx))
    }

    fn render_header(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let hover_text = theme.text_primary;
        let kind = self.query.kind;
        div()
            .px_2()
            .py(px(6.))
            .flex()
            .items_center()
            .map(|this| match self.is_collapsed {
                true => this.justify_center(),
                false => this.justify_between(),
            })
            .child(
                div()
                    .id("library-toggle")
                    .debug_selector(|| "library-toggle".into())
                    .flex()
                    .items_center()
                    .gap_3()
                    .px(px(10.))
                    .py_2()
                    .cursor_pointer()
                    .text_color(theme.text_secondary)
                    .hover(move |style| style.text_color(hover_text))
                    .when(self.is_collapsed, |this| {
                        this.justify_center().w_full().px_0()
                    })
                    .child(
                        svg()
                            .path("icons/library.svg")
                            .size(px(20.))
                            .text_color(theme.text_secondary),
                    )
                    .when(!self.is_collapsed, |this| {
                        this.child(
                            div()
                                .text_size(px(14.))
                                .line_height(px(20.))
                                .font_weight(TypeRole::TitleSmall.emphasized_weight())
                                .child("Your Library"),
                        )
                    })
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(CollapseRequested))),
            )
            .when(!self.is_collapsed, |this| {
                this.children(kind.map(|kind| {
                    div()
                        .id("library-show-all")
                        .px(px(10.))
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .font_weight(TypeRole::LabelMedium.weight())
                        .text_color(theme.text_muted)
                        .hover(move |style| style.text_color(hover_text))
                        .cursor_pointer()
                        .child("Show all")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select(AppView::LibraryViewAll(kind), cx)
                        }))
                }))
            })
    }
}

impl Render for LibraryPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(test)]
        crate::redraw::record_render(cx);
        let theme = *DerivedTheme::global(cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .min_h_0()
            .child(self.render_header(&theme, cx))
            .when(!self.is_collapsed, |this| {
                this.child(self.render_chips(&theme, cx))
                    .child(self.render_tools(&theme, cx))
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("library-list")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll_handle)
                            .px(px(6.))
                            .pb_2()
                            .child(self.render_items(&theme, cx)),
                    )
                    .child(self.list_width.probe())
                    .child(self.smooth_scroll.render_listener())
                    .child(render_scrollbar(&self.scroll_handle, &theme)),
            )
    }
}
