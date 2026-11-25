use super::CardRow;
use crate::appearance::{render_tracked_line, DerivedTheme, TypeRole};
use crate::artwork::TidalImage;
use crate::navigation::ViewSelected;
use crate::pages::item::{self, ItemAction, ItemKind};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

impl CardRow {
    pub(super) fn render_arrow(
        &self,
        id: &'static str,
        icon: &'static str,
        is_enabled: bool,
        direction: f32,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let (inset, inset_hover) = (theme.bg_inset, theme.bg_inset_hover);
        div()
            .id(id)
            .debug_selector(|| id.to_string())
            .size(px(32.))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .map(|this| {
                if is_enabled {
                    this.cursor_pointer()
                        .bg(inset)
                        .text_color(theme.text_primary)
                        .hover(move |style| style.bg(inset_hover))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.scroll_by_page(direction, cx)),
                        )
                } else {
                    this.text_color(theme.text_disabled)
                }
            })
            .child(svg().path(icon).size(px(18.)).text_color(if is_enabled {
                theme.text_primary
            } else {
                theme.text_disabled
            }))
    }

    pub(super) fn render_title(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> AnyElement {
        let heading = |text: String| {
            div()
                .min_w_0()
                .text_size(px(22.))
                .font_weight(TypeRole::TitleLarge.emphasized_weight())
                .text_color(theme.text_primary)
                .truncate()
                .child(text)
        };
        let Some(context) = self.spec.header.clone() else {
            return heading(self.spec.title.clone())
                .id("row-title")
                .cursor_pointer()
                .hover(|style| style.underline())
                .into_any_element();
        };
        let is_artist = item::kind(&context, None) == ItemKind::Artist;
        let view = if item::kind(&context, None) == ItemKind::Track {
            context.get("album").and_then(item::build_album_view)
        } else {
            match item::resolve_action(&context, None) {
                ItemAction::Open(view) => Some(view),
                _ => None,
            }
        };
        div()
            .id("row-context")
            .flex()
            .items_center()
            .gap_3()
            .min_w_0()
            .cursor_pointer()
            .child(
                div()
                    .size(px(48.))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .bg(theme.bg_surface_hover)
                    .map(|this| {
                        if is_artist {
                            this.rounded_full()
                        } else {
                            this.rounded(px(4.))
                        }
                    })
                    .child(TidalImage::new(
                        item::image(&context, 160),
                        crate::artwork::ImageKind::Album,
                    )),
            )
            .child(
                div()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(TypeRole::BodyMedium.weight())
                            .text_color(theme.text_muted)
                            .truncate()
                            .child(self.spec.title.clone()),
                    )
                    .child(heading(item::title(&context))),
            )
            .when_some(view, |this, view| {
                this.on_click(cx.listener(move |_, _, _, cx| cx.emit(ViewSelected(view.clone()))))
            })
            .into_any_element()
    }

    pub(super) fn render_view_all(
        &self,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let view = self.spec.view_all.clone()?;
        let hover_text = theme.text_primary;
        let label = div()
            .id("row-view-all")
            .debug_selector(|| "row-view-all".to_string())
            .ml_2()
            .text_size(px(13.))
            .font_weight(TypeRole::LabelLarge.emphasized_weight())
            .text_color(theme.text_muted)
            .cursor_pointer()
            .hover(move |style| style.text_color(hover_text))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(ViewSelected(view.clone()))));
        Some(if self.spec.is_inset {
            label.px_3().py(px(6.)).child("View all").into_any_element()
        } else {
            label
                .child(render_tracked_line("VIEW ALL", 13., 0.05))
                .into_any_element()
        })
    }
}
