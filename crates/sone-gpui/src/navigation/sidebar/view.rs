use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use std::time::Duration;

use super::{Sidebar, COLLAPSED_WIDTH, EXPANDED_WIDTH};
use crate::appearance::{ease_in_out, render_scrollbar, DerivedTheme, TypeRole};
use crate::navigation::{AppView, LibraryFilter};
use crate::offline::render_sidebar_status;

impl Sidebar {
    fn render_nav_button(
        &self,
        id: &'static str,
        icon: &'static str,
        label: &'static str,
        view: AppView,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_active = std::mem::discriminant(&self.current_view) == std::mem::discriminant(&view);
        let hover_bg = theme.border_subtle;
        let hover_text = theme.text_primary;
        let should_show_unseen_dot =
            view == AppView::Feed && self.feed_unseen.read(cx).has_unseen();
        div()
            .id(id)
            .tooltip(move |window, cx| Tooltip::new(label).build(window, cx))
            .w_full()
            .flex()
            .items_center()
            .gap_3()
            .px(px(10.))
            .py(px(10.))
            .rounded_md()
            .cursor_pointer()
            .when(self.is_collapsed, |this| this.justify_center().px_0())
            .map(|this| {
                if is_active {
                    this.text_color(theme.text_primary).bg(theme.hl_med)
                } else {
                    this.text_color(theme.text_secondary)
                        .hover(move |style| style.text_color(hover_text).bg(hover_bg))
                }
            })
            .child(
                div()
                    .relative()
                    .child(svg().path(icon).size(px(20.)).text_color(if is_active {
                        theme.text_primary
                    } else {
                        theme.text_secondary
                    }))
                    .when(should_show_unseen_dot, |this| {
                        this.child(
                            div()
                                .debug_selector(|| "feed-unseen-dot".into())
                                .absolute()
                                .top(px(-4.))
                                .right(px(-4.))
                                .size(px(12.))
                                .rounded_full()
                                .border_2()
                                .border_color(theme.bg_sidebar)
                                .bg(theme.accent),
                        )
                    }),
            )
            .when(!self.is_collapsed, |this| {
                this.child(
                    div()
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .font_weight(TypeRole::LabelLarge.weight())
                        .child(label),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| this.navigate(view.clone(), cx)))
    }
    fn render_filter_pill(
        &self,
        filter: LibraryFilter,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_active = self.active_filter == filter;
        let hover_bg = theme.bg_inset;
        div()
            .id(filter.label())
            .px(px(10.))
            .py_1()
            .rounded_full()
            .text_size(px(12.))
            .line_height(px(16.))
            .font_weight(TypeRole::LabelMedium.weight())
            .whitespace_nowrap()
            .cursor_pointer()
            .map(|this| {
                if is_active {
                    this.bg(theme.accent.alpha(0.15)).text_color(theme.accent)
                } else {
                    this.bg(theme.hl_med)
                        .text_color(theme.text_secondary)
                        .hover(move |style| style.bg(hover_bg))
                }
            })
            .child(filter.label())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.active_filter = filter;
                cx.notify();
            }))
    }
}

impl Render for Sidebar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let library_hover = theme.text_primary;
        let show_all_hover = theme.text_primary;
        let (from_width, to_width) = if self.is_collapsed {
            (EXPANDED_WIDTH, COLLAPSED_WIDTH)
        } else {
            (COLLAPSED_WIDTH, EXPANDED_WIDTH)
        };
        let sidebar = div()
            .id("sidebar")
            .debug_selector(|| "sidebar".into())
            .h_full()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(px(to_width))
            .bg(theme.bg_sidebar)
            .border_r_1()
            .border_color(theme.border_subtle)
            .child(
                div()
                    .px_2()
                    .pt_3()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(self.render_nav_button(
                        "nav-home",
                        "icons/house.svg",
                        "Home",
                        AppView::Home,
                        &theme,
                        cx,
                    ))
                    .child(self.render_nav_button(
                        "nav-explore",
                        "icons/compass.svg",
                        "Explore",
                        AppView::Explore,
                        &theme,
                        cx,
                    ))
                    .child(self.render_nav_button(
                        "nav-feed",
                        "icons/bell.svg",
                        "Feed",
                        AppView::Feed,
                        &theme,
                        cx,
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .child(
                        div()
                            .px_2()
                            .py(px(6.))
                            .flex()
                            .items_center()
                            .map(|this| {
                                if self.is_collapsed {
                                    this.justify_center()
                                } else {
                                    this.justify_between()
                                }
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
                                    .hover(move |style| style.text_color(library_hover))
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
                                                .font_weight(
                                                    TypeRole::TitleSmall.emphasized_weight(),
                                                )
                                                .child("Your Library"),
                                        )
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_collapsed(cx);
                                    })),
                            )
                            .when(!self.is_collapsed, |this| {
                                let filter = self.active_filter;
                                let sort_dropdown = self.sort_dropdowns[LibraryFilter::ALL
                                    .iter()
                                    .position(|candidate| *candidate == filter)
                                    .unwrap_or_default()]
                                .clone();
                                this.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .child(sort_dropdown)
                                        .child(
                                            div()
                                                .id("library-show-all")
                                                .px(px(10.))
                                                .text_size(px(12.))
                                                .line_height(px(16.))
                                                .font_weight(TypeRole::LabelMedium.weight())
                                                .text_color(theme.text_muted)
                                                .hover(move |style| {
                                                    style.text_color(show_all_hover)
                                                })
                                                .cursor_pointer()
                                                .child("Show all")
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.navigate(
                                                        AppView::LibraryViewAll(filter),
                                                        cx,
                                                    )
                                                })),
                                        ),
                                )
                            }),
                    )
                    .when(!self.is_collapsed, |this| {
                        this.child(
                            div().px_2().pb_2().flex().gap(px(6.)).children(
                                LibraryFilter::ALL
                                    .into_iter()
                                    .map(|filter| self.render_filter_pill(filter, &theme, cx)),
                            ),
                        )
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
                                    .child(self.render_library_items(&theme, cx)),
                            )
                            .child(self.smooth_scroll.render_listener())
                            .child(render_scrollbar(&self.scroll_handle, &theme)),
                    ),
            )
            .children(render_sidebar_status(self.is_collapsed, &theme, cx));
        let from_width = if self.collapse_count == 0 {
            to_width
        } else {
            from_width
        };
        sidebar.with_animation(
            ("sidebar-width", self.collapse_count),
            Animation::new(Duration::from_millis(300)).with_easing(ease_in_out),
            move |this, progress| this.w(px(from_width + (to_width - from_width) * progress)),
        )
    }
}
