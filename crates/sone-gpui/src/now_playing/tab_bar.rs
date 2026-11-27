use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::state::DrawerTab;
use super::view::DrawerView;
use crate::appearance::DerivedTheme;
use crate::maximized_player::MaximizedPlayer;
use crate::tab::Tab;

const CRAMPED_ROW_WIDTH: f32 = 340.;

impl DrawerView {
    pub(super) fn render_tab_bar(
        &self,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active_tab = self.drawer.read(cx).tab(cx);
        let row_width = self.tab_row.get();
        let is_narrow = row_width
            .zip(self.labeled_tabs.get())
            .is_some_and(|(row, labeled_tabs)| row < labeled_tabs);
        let is_cramped = self.is_mobile && row_width.is_some_and(|row| row < CRAMPED_ROW_WIDTH);
        div()
            .flex()
            .items_center()
            .justify_between()
            .px_6()
            .pt_5()
            .pb_2()
            .child(
                div()
                    .id("drawer-tabs")
                    .debug_selector(|| "drawer-tabs".into())
                    .relative()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .overflow_x_scroll()
                    .child(self.tab_row.probe())
                    .child(
                        div()
                            .relative()
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap_1()
                            .when(!is_narrow, |this| this.child(self.labeled_tabs.probe()))
                            .children(DrawerTab::tabs_for(self.is_mobile).iter().map(|&tab| {
                                let is_active = tab == active_tab;
                                render_tab(tab, is_active, cx)
                                    .with_icon_only(is_narrow && (is_cramped || !is_active))
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap_1()
                    .ml_2()
                    .child(
                        render_round_button(
                            "drawer-fullscreen",
                            "icons/maximize-2.svg",
                            Some("Fullscreen player"),
                            theme,
                        )
                        .on_click(|_, _, cx| {
                            MaximizedPlayer::global(cx)
                                .update(cx, |state, cx| state.set_open(true, cx));
                        }),
                    )
                    .child(
                        render_round_button("drawer-close", "icons/x.svg", None, theme).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.drawer.update(cx, |drawer, cx| drawer.close(cx));
                            }),
                        ),
                    ),
            )
    }
}

fn render_tab(tab: DrawerTab, is_active: bool, cx: &mut Context<DrawerView>) -> Tab {
    let id = format!("drawer-tab-{}", tab.label());
    Tab::new(SharedString::from(id.clone()), tab.label())
        .icon(tab.icon())
        .active(is_active)
        .selector(id)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.drawer
                .update(cx, |drawer, cx| drawer.select_tab(tab, cx));
        }))
}

fn render_round_button(
    id: &'static str,
    icon: &'static str,
    tooltip: Option<&'static str>,
    theme: &DerivedTheme,
) -> Stateful<Div> {
    let (hover_background, hover_text) = (theme.hl_med, theme.text_primary);
    div()
        .id(id)
        .debug_selector(|| id.to_string())
        .group(id)
        .size_8()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .hover(move |style| style.bg(hover_background))
        .when_some(tooltip, |this, tooltip| {
            this.tooltip(move |window, cx| {
                crate::appearance::new_tooltip(tooltip).build(window, cx)
            })
        })
        .child(
            svg()
                .path(icon)
                .size(px(18.))
                .text_color(theme.text_muted)
                .group_hover(id, move |style| style.text_color(hover_text)),
        )
}
