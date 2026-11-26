use super::bio::render_bio;
use super::{ArtistContent, ArtistView};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{ImageKind, TidalImage};
use crate::modal::{CloseButton, Modal};
use crate::navigation::{AppView, ViewSelected};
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
        let dismiss = move |_: &mut Window, cx: &mut App| {
            dismiss_view.update(cx, |this, cx| {
                this.is_bio_open = false;
                cx.notify();
            });
        };
        let card = Modal::new("modal-backdrop", dismiss.clone())
            .panel(|panel| panel.w(px(700.)).max_w(relative(0.9)).max_h(relative(0.8)))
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
                    .child(CloseButton::new("bio-close", dismiss)),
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
        let viewport = window.viewport_size();
        deferred(
            anchored()
                .position(point(px(0.), px(0.)))
                .anchor(Anchor::TopLeft)
                .snap_to_window()
                .child(div().w(viewport.width).h(viewport.height).child(card)),
        )
        .with_priority(2)
    }
}
