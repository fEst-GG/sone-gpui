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
        let should_show_unseen_dot =
            view == AppView::Feed && self.feed_unseen.read(cx).has_unseen();
        div()
            .id(id)
            .tooltip(move |window, cx| new_tooltip(label).build(window, cx))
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
}

impl Render for Sidebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(test)]
        crate::redraw::record_render(cx);
        let theme = *DerivedTheme::global(cx);
        div()
            .id("sidebar")
            .debug_selector(|| "sidebar".into())
            .size_full()
            .flex()
            .flex_col()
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
                    .min_h_0()
                    .child(render_cached(self.panel.clone(), window).size_full()),
            )
            .children(render_sidebar_status(self.is_collapsed, &theme, cx))
    }
}
