use super::{pick_icon, ExploreView};
use crate::appearance::{render_tracked_text, DerivedTheme, TypeRole};
use crate::navigation::{AppView, ViewSelected};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

impl ExploreView {
    pub(super) fn render_pill_section(
        &mut self,
        index: usize,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let section = &self.pills[index];
        let is_left_enabled = section.scroll.can_scroll_left();
        let is_right_enabled = section.scroll.can_scroll_right();
        let hover = theme.bg_inset_hover;
        let arrow = |id: &'static str,
                     icon: &'static str,
                     is_enabled: bool,
                     direction: f32,
                     cx: &mut Context<Self>| {
            div()
                .id(ElementId::NamedInteger(id.into(), index as u64))
                .size(px(32.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .when(is_enabled, |this| {
                    this.cursor_pointer()
                        .bg(theme.bg_inset)
                        .hover(move |style| style.bg(hover))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.pills[index].scroll.scroll_by(direction, 0.8, 0., cx)
                        }))
                })
                .when(!is_enabled, |this| this.opacity(0.))
                .child(
                    svg()
                        .path(icon)
                        .size(px(18.))
                        .text_color(theme.text_primary),
                )
        };
        let links = section.links.clone();
        let api_path = section.api_path.clone();
        let title = section.title.clone();
        let hover_text = theme.text_primary;
        div()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .mb_4()
                    .child(
                        div()
                            .font_weight(TypeRole::TitleLarge.emphasized_weight())
                            .text_color(theme.text_primary)
                            .child(render_tracked_text(&title, 20., -0.025)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .when_some(api_path, |this, api_path| {
                                this.child(
                                    div()
                                        .id(ElementId::NamedInteger(
                                            "explore-view-all".into(),
                                            index as u64,
                                        ))
                                        .mr_2()
                                        .text_size(px(14.))
                                        .font_weight(TypeRole::LabelLarge.emphasized_weight())
                                        .text_color(theme.text_muted)
                                        .cursor_pointer()
                                        .hover(move |style| style.text_color(hover_text))
                                        .child("View all")
                                        .on_click(cx.listener(move |_, _, _, cx| {
                                            cx.emit(ViewSelected(AppView::ExplorePage {
                                                api_path: api_path.clone(),
                                                title: title.clone(),
                                            }))
                                        })),
                                )
                            })
                            .child(arrow(
                                "explore-left",
                                "icons/chevron-left.svg",
                                is_left_enabled,
                                -1.,
                                cx,
                            ))
                            .child(arrow(
                                "explore-right",
                                "icons/chevron-right.svg",
                                is_right_enabled,
                                1.,
                                cx,
                            )),
                    ),
            )
            .child(
                div()
                    .id(ElementId::NamedInteger(
                        "explore-pills".into(),
                        index as u64,
                    ))
                    .flex()
                    .gap_3()
                    .pb_1()
                    .overflow_x_scroll()
                    .restrict_scroll_to_axis()
                    .track_scroll(self.pills[index].scroll.handle())
                    .children(links.into_iter().enumerate().map(|(position, link)| {
                        let target = link.clone();
                        div()
                            .id(ElementId::NamedInteger(
                                format!("pill-{index}").into(),
                                position as u64,
                            ))
                            .debug_selector(|| format!("pill-{index}-{position}"))
                            .flex_shrink_0()
                            .px_6()
                            .py_3()
                            .rounded_lg()
                            .bg(theme.bg_inset)
                            .hover(move |style| style.bg(hover))
                            .cursor_pointer()
                            .whitespace_nowrap()
                            .text_size(px(15.))
                            .line_height(px(23.))
                            .font_weight(TypeRole::LabelLarge.weight())
                            .text_color(theme.text_primary)
                            .child(link.title)
                            .on_click(cx.listener(move |this, _, _, cx| this.open(&target, cx)))
                    })),
            )
            .child(self.pills[index].scroll.probe())
    }

    pub(super) fn render_icon_grid(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let hover_text = theme.text_primary;
        div()
            .pt_6()
            .grid()
            .grid_cols(3)
            .gap_x(px(48.))
            .gap_y_6()
            .children(self.icons.iter().enumerate().map(|(index, link)| {
                let target = link.clone();
                let group = SharedString::from(format!("explore-icon-{index}"));
                div()
                    .id(ElementId::NamedInteger("explore-icon".into(), index as u64))
                    .group(group.clone())
                    .flex()
                    .items_center()
                    .gap_4()
                    .cursor_pointer()
                    .child(
                        svg()
                            .path(pick_icon(&link.title))
                            .size(px(24.))
                            .text_color(theme.text_muted)
                            .group_hover(group.clone(), move |style| style.text_color(hover_text)),
                    )
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(TypeRole::LabelLarge.weight())
                            .text_color(theme.text_muted)
                            .group_hover(group, move |style| style.text_color(hover_text))
                            .child(link.title.clone()),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.open(&target, cx)))
            }))
    }
}
