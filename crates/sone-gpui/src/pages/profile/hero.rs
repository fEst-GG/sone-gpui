use super::{format_meta_line, ProfileData, ProfileView, HERO_HEIGHT};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{read_image_status, render_image, ImageStatus};
use crate::navigation::{AppView, ViewSelected};
use crate::pages::artist::bio::render_bio;
use crate::pages::page::render_page_container;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

impl ProfileView {
    pub(super) fn render_hero(
        &self,
        data: &ProfileData,
        theme: &DerivedTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let base = theme.bg_base;
        let tiles = data.hero.as_ref().and_then(|(url, aspect)| {
            match read_image_status(url, px(HERO_HEIGHT * aspect.min(1.)), window, cx) {
                ImageStatus::Ready(image) => Some((image, *aspect)),
                _ => None,
            }
        });
        let meta = format_meta_line(data.handle.as_deref(), data.fan_count);
        let has_artist = data.artist_id.is_some();
        let share = data
            .artist_id
            .map(|id| format!("https://tidal.com/artist/{id}/u"));
        let render_action = |id: &'static str, icon: &'static str, label: &'static str| {
            let hover_text = theme.text_primary;
            div()
                .id(id)
                .flex()
                .flex_col()
                .items_center()
                .gap(px(6.))
                .cursor_pointer()
                .text_color(theme.text_secondary)
                .hover(move |style| style.text_color(hover_text))
                .child(
                    svg()
                        .path(icon)
                        .size(px(22.))
                        .text_color(theme.text_secondary),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .font_weight(TypeRole::LabelSmall.emphasized_weight())
                        .child(label),
                )
        };
        let bio = (!data.bio.is_empty()).then(|| {
            let view = cx.entity();
            div()
                .mt_3()
                .max_h(px(72.))
                .overflow_hidden()
                .child(render_bio(
                    &data.bio,
                    "profile-bio",
                    theme,
                    move |artist_id, name, _, cx| {
                        view.update(cx, |_, cx| {
                            cx.emit(ViewSelected(AppView::Artist { artist_id, name }))
                        });
                    },
                ))
        });
        div()
            .relative()
            .w_full()
            .h(px(HERO_HEIGHT))
            .overflow_hidden()
            .flex()
            .items_end()
            .mb_8()
            .when_some(tiles, |this, (image, aspect)| {
                let tile_width = HERO_HEIGHT * aspect;
                this.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .justify_center()
                        .overflow_hidden()
                        .children((0..7).map(|tile| {
                            div()
                                .h_full()
                                .w(px(tile_width))
                                .flex_shrink_0()
                                .when(tile != 3, |this| this.opacity(0.4))
                                .child(
                                    render_image(&image)
                                        .size_full()
                                        .object_fit(ObjectFit::Cover),
                                )
                        })),
                )
            })
            .child(div().absolute().inset_0().bg(linear_gradient(
                180.,
                linear_color_stop(base.alpha(0.5), 0.),
                linear_color_stop(base, 1.),
            )))
            .child(div().absolute().inset_0().bg(linear_gradient(
                90.,
                linear_color_stop(base.alpha(0.85), 0.),
                linear_color_stop(base.alpha(0.), 1.),
            )))
            .child(
                render_page_container().relative().w_full().child(
                    div()
                        .px_8()
                        .pb_6()
                        .child(
                            div()
                                .max_w(px(820.))
                                .min_w_0()
                                .child(
                                    div()
                                        .pb_1()
                                        .text_size(px(56.))
                                        .line_height(px(61.6))
                                        .font_weight(TypeRole::DisplayLarge.emphasized_weight())
                                        .text_color(theme.text_primary)
                                        .text_ellipsis()
                                        .line_clamp(2)
                                        .child(data.name.clone()),
                                )
                                .when(!meta.is_empty(), |this| {
                                    this.child(
                                        div()
                                            .mt_4()
                                            .text_size(px(14.))
                                            .font_weight(TypeRole::LabelLarge.emphasized_weight())
                                            .text_color(theme.text_secondary)
                                            .child(meta),
                                    )
                                })
                                .children(bio),
                        )
                        .child(
                            div()
                                .mt_6()
                                .flex()
                                .items_center()
                                .gap(px(28.))
                                .when(has_artist, |this| {
                                    this.child(render_action(
                                        "profile-edit",
                                        "icons/pencil.svg",
                                        "Edit profile",
                                    ))
                                })
                                .when_some(share, |this, url| {
                                    this.child(
                                        render_action("profile-share", "icons/share.svg", "Share")
                                            .on_click(cx.listener(move |_, _, _, cx| {
                                                crate::pages::controls::copy_share_link(
                                                    url.clone(),
                                                    cx,
                                                )
                                            })),
                                    )
                                }),
                        ),
                ),
            )
    }

    pub(super) fn render_socials(&self, data: &ProfileData, theme: &DerivedTheme) -> Option<Div> {
        if data.socials.is_empty() {
            return None;
        }
        let hover_text = theme.text_primary;
        Some(
            div()
                .px_8()
                .pb_8()
                .child(
                    div()
                        .mb_4()
                        .text_size(px(22.))
                        .line_height(px(28.))
                        .font_weight(TypeRole::TitleLarge.emphasized_weight())
                        .text_color(theme.text_primary)
                        .child("Social"),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .children(data.socials.iter().map(|(link_type, label, href)| {
                            let href = href.clone();
                            div()
                                .id(*link_type)
                                .w_auto()
                                .flex()
                                .items_center()
                                .gap_3()
                                .cursor_pointer()
                                .text_color(theme.text_secondary)
                                .hover(move |style| style.text_color(hover_text))
                                .child(
                                    svg()
                                        .path(format!(
                                            "icons/social-{}.svg",
                                            link_type.to_lowercase()
                                        ))
                                        .size(px(20.))
                                        .text_color(theme.text_secondary),
                                )
                                .child(
                                    div()
                                        .text_size(px(14.))
                                        .font_weight(TypeRole::LabelLarge.emphasized_weight())
                                        .child(*label),
                                )
                                .on_click(move |_, _, cx| cx.open_url(&href))
                        })),
                ),
        )
    }
}
