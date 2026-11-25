use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::state::DrawerTab;
use super::view::DrawerView;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::maximized_player::MaximizedPlayer;

impl DrawerView {
    pub(super) fn render_tab_bar(
        &self,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active_tab = self.drawer.read(cx).tab();
        div()
            .flex()
            .items_center()
            .justify_between()
            .px_6()
            .pt_5()
            .pb_2()
            .child(
                div().flex().flex_wrap().items_center().gap_1().children(
                    DrawerTab::ALL
                        .into_iter()
                        .map(|tab| render_tab(tab, tab == active_tab, theme, cx)),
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

fn render_tab(
    tab: DrawerTab,
    is_active: bool,
    theme: &DerivedTheme,
    cx: &mut Context<DrawerView>,
) -> impl IntoElement {
    let (hover_background, hover_text) = (theme.hl_faint, theme.text_primary);
    let group = SharedString::from(format!("drawer-tab-{}", tab.label()));
    let color = if is_active {
        theme.text_primary
    } else {
        theme.text_muted
    };
    div()
        .id(group.clone())
        .debug_selector(|| group.to_string())
        .group(group.clone())
        .flex()
        .items_center()
        .gap_2()
        .px_4()
        .py_2()
        .rounded_full()
        .text_size(px(13.))
        .font_weight(TypeRole::LabelMedium.weight())
        .text_color(color)
        .map(|this| {
            if is_active {
                this.bg(theme.hl_strong)
            } else {
                this.hover(move |style| style.bg(hover_background).text_color(hover_text))
            }
        })
        .on_click(cx.listener(move |this, _, _, cx| {
            this.drawer
                .update(cx, |drawer, cx| drawer.select_tab(tab, cx));
        }))
        .child(
            svg()
                .path(tab.icon())
                .size(px(14.))
                .flex_shrink_0()
                .text_color(color)
                .when(!is_active, |this| {
                    this.group_hover(group, move |style| style.text_color(hover_text))
                }),
        )
        .child(tab.label())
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
                gpui_kit::component::tooltip::Tooltip::new(tooltip).build(window, cx)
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
