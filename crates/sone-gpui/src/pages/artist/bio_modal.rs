use super::bio::render_bio;
use super::{ArtistContent, ArtistView};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{ImageKind, TidalImage};
use crate::navigation::{AppView, ViewSelected};
use crate::pages::overlay::render_modal;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

impl ArtistView {
    pub(super) fn render_bio_modal(
        &self,
        content: &ArtistContent,
        window: &Window,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let view = cx.entity();
        let dismiss_view = view.clone();
        let avatar = content
            .hero_sources
            .get(self.hero_index)
            .and_then(|source| source.url(false));
        let source_line = content.data.bio_source.clone();
        let card = div()
            .w(px(700.))
            .max_w(relative(0.9))
            .max_h(relative(0.8))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded_xl()
            .bg(theme.bg_elevated)
            .shadow_2xl()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_6()
                    .pt_5()
                    .pb_4()
                    .child(
                        div()
                            .size(px(44.))
                            .flex_shrink_0()
                            .rounded_full()
                            .overflow_hidden()
                            .bg(theme.bg_surface_hover)
                            .child(TidalImage::new(avatar, ImageKind::Artist).circle()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(15.))
                                    .font_weight(TypeRole::TitleSmall.emphasized_weight())
                                    .text_color(theme.text_primary)
                                    .child(self.display_name()),
                            )
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(theme.text_muted)
                                    .child("Biography"),
                            ),
                    )
                    .child({
                        let hover_bg = theme.bg_inset;
                        div()
                            .id("bio-close")
                            .size(px(32.))
                            .flex_shrink_0()
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |style| style.bg(hover_bg))
                            .child(
                                svg()
                                    .path("icons/x.svg")
                                    .size(px(18.))
                                    .text_color(theme.text_muted),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.is_bio_open = false;
                                cx.notify();
                            }))
                    }),
            )
            .child(
                div()
                    .id("bio-body")
                    .px_6()
                    .pb_6()
                    .overflow_y_scroll()
                    .child(render_bio(
                        &content.bio,
                        "bio",
                        theme,
                        move |artist_id, name, _, cx| {
                            view.update(cx, |this, cx| {
                                this.is_bio_open = false;
                                cx.emit(ViewSelected(AppView::Artist { artist_id, name }));
                                cx.notify();
                            });
                        },
                    ))
                    .when_some(source_line, |this, source| {
                        this.child(
                            div()
                                .mt_6()
                                .text_size(px(12.))
                                .text_color(theme.text_faint)
                                .italic()
                                .child(format!("Artist bio from {source}")),
                        )
                    }),
            );
        render_modal(
            window,
            move |_, cx| {
                dismiss_view.update(cx, |this, cx| {
                    this.is_bio_open = false;
                    cx.notify();
                });
            },
            card,
        )
    }
}
