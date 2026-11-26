use super::CardRow;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::TidalImage;
use crate::navigation::ViewSelected;
use crate::pages::item::{self, ItemAction, ItemKind};
use crate::section_header::{
    render_section_title, HeaderSize, ScrollArrows, SectionHeader, ViewAll, ViewAllStyle,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

impl CardRow {
    pub(super) fn render_header(
        &self,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> SectionHeader {
        let arrows = ScrollArrows::new(
            "row",
            self.scroll.can_scroll_left(),
            self.scroll.can_scroll_right(),
            cx.listener(|this, direction: &f32, _, cx| this.scroll_by_page(*direction, cx)),
        );
        let mut header = SectionHeader::new(self.spec.title.clone()).arrows(arrows);
        if let Some(context) = self.spec.header.clone() {
            header = header.title_element(self.render_context(&context, theme, cx));
        }
        if let Some(view) = self.spec.view_all.clone() {
            let style = if self.spec.is_inset {
                ViewAllStyle::Padded
            } else {
                ViewAllStyle::Uppercase
            };
            header = header.view_all(
                ViewAll::new(
                    "row-view-all",
                    style,
                    cx.listener(move |_, _, _, cx| cx.emit(ViewSelected(view.clone()))),
                )
                .selector("row-view-all"),
            );
        }
        header
    }

    fn render_context(
        &self,
        context: &serde_json::Value,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_artist = item::kind(context, None) == ItemKind::Artist;
        let view = if item::kind(context, None) == ItemKind::Track {
            context.get("album").and_then(item::build_album_view)
        } else {
            match item::resolve_action(context, None) {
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
                        item::image(context, 160),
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
                    .child(render_section_title(
                        item::title(context),
                        HeaderSize::Large,
                        theme,
                    )),
            )
            .when_some(view, |this, view| {
                this.on_click(cx.listener(move |_, _, _, cx| cx.emit(ViewSelected(view.clone()))))
            })
            .into_any_element()
    }
}
