use crate::appearance::new_tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::Sidebar;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::navigation::AppView;
use crate::offline::render_sidebar_status;
use crate::redraw::render_cached;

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
        let is_row = self.is_compact() && !self.is_rail();
        let should_show_unseen_dot =
            view == AppView::Feed && self.feed_unseen.read(cx).has_unseen();
        let saved_count = match view {
            AppView::SaveForLater => self.saved_for_later.read(cx).count(),
            _ => 0,
        };
        div()
            .id(id)
            .debug_selector(|| id.into())
            .tooltip(move |window, cx| new_tooltip(label).build(window, cx))
            .flex()
            .items_center()
            .gap_3()
            .px(px(10.))
            .py(px(10.))
            .rounded_md()
            .cursor_pointer()
            .map(|this| match is_row {
                true => this.flex_1().py(px(6.)),
                false => this.w_full(),
            })
            .when(self.is_rail() || is_row, |this| {
                this.justify_center().px_0()
            })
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
                    .when(is_active, |this| {
                        this.debug_selector(|| format!("nav-active-{}", label.to_lowercase()))
                    })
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
            .when(!self.is_rail() && !is_row, |this| {
                this.child(
                    div()
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .font_weight(TypeRole::LabelLarge.weight())
                        .whitespace_nowrap()
                        .child(label),
                )
                .when(saved_count > 0, |this| {
                    this.child(
                        div()
                            .debug_selector(|| "saved-count".into())
                            .ml_auto()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(theme.text_muted)
                            .child(saved_count.to_string()),
                    )
                })
            })
            .on_click(cx.listener(move |this, _, _, cx| this.navigate(view.clone(), cx)))
    }
}

pub(super) const EDGE_WIDTH: f32 = 8.;

struct EdgeDrag;

struct EmptyDragView;

impl Render for EmptyDragView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn render_resize_cursor() -> impl IntoElement {
    canvas(
        |_, _, _| {},
        |_, _, window, _| window.set_window_cursor_style(CursorStyle::ResizeLeftRight),
    )
    .absolute()
    .size_0()
}

impl Sidebar {
    fn render_edge(&self, theme: &DerivedTheme) -> impl IntoElement {
        let hover_bg = theme.accent.alpha(0.4);
        div()
            .id("sidebar-edge")
            .debug_selector(|| "sidebar-edge".into())
            .absolute()
            .top_0()
            .right_0()
            .h_full()
            .w(px(EDGE_WIDTH))
            .occlude()
            .cursor_col_resize()
            .hover(move |style| style.bg(hover_bg))
            .on_drag(EdgeDrag, |_, _, _, cx| cx.new(|_| EmptyDragView))
    }
}

impl Sidebar {
    fn render_nav(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let is_row = self.is_compact() && !self.is_rail();
        div()
            .px_2()
            .pt_3()
            .flex()
            .map(|this| match is_row {
                true => this.flex_row().pb_1(),
                false => this.flex_col(),
            })
            .gap(px(2.))
            .child(self.render_nav_button(
                "nav-home",
                "icons/house.svg",
                "Home",
                AppView::Home,
                theme,
                cx,
            ))
            .child(self.render_nav_button(
                "nav-explore",
                "icons/compass.svg",
                "Explore",
                AppView::Explore,
                theme,
                cx,
            ))
            .child(self.render_nav_button(
                "nav-feed",
                "icons/bell.svg",
                "Feed",
                AppView::Feed,
                theme,
                cx,
            ))
            .child(self.render_nav_button(
                "nav-save-for-later",
                "icons/bookmark.svg",
                "Save for Later",
                AppView::SaveForLater,
                theme,
                cx,
            ))
    }

    fn render_body(
        &self,
        theme: &DerivedTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let nav = div()
            .relative()
            .child(self.render_nav(theme, cx))
            .child(self.nav_bounds.probe());
        let status = render_sidebar_status(self.is_rail(), self.is_compact(), theme, cx);
        if self.is_compact() {
            return div()
                .id("sidebar-column")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .restrict_scroll_to_axis()
                .child(
                    div()
                        .min_h_full()
                        .flex()
                        .flex_col()
                        .child(nav)
                        .child(self.panel.clone())
                        .children(status),
                )
                .into_any_element();
        }
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(nav)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .when(!self.is_fullscreen(), |this| {
                        this.child(render_cached(self.panel.clone(), window).size_full())
                    }),
            )
            .children(status)
            .into_any_element()
    }
}

impl Render for Sidebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(test)]
        crate::redraw::record_render(cx);
        let theme = *DerivedTheme::global(cx);
        self.is_resizing = self.is_resizing && cx.has_active_drag();
        let is_resizing = self.is_resizing;
        div()
            .id("sidebar")
            .relative()
            .debug_selector(|| "sidebar".into())
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.bg_sidebar)
            .border_r_1()
            .border_color(theme.border_subtle)
            .child(self.render_body(&theme, window, cx))
            .on_drag_move(cx.listener(|this, event: &DragMoveEvent<EdgeDrag>, _, cx| {
                this.drag_to(f32::from(event.event.position.x - event.bounds.left()), cx);
            }))
            .when(!self.is_fullscreen() && !self.is_adapted(), |this| {
                this.child(self.render_edge(&theme))
            })
            .when(is_resizing, |this| this.child(render_resize_cursor()))
    }
}
