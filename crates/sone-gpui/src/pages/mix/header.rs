use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{MixData, MixView};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_artist_image_url, ImageKind, TidalImage};
use crate::format::format_total_duration;
use crate::menu::MenuTarget;
use crate::pages::banner::{render_cover_banner, to_low_resolution_url, BannerVariant};
use crate::pages::controls::{render_action_buttons, render_source_buttons, ActionButton};
use crate::pages::detail::render_cover_box;
use crate::pages::detail_header::DetailHeader;
use crate::pages::links::render_artist_links;
use crate::pages::text::format_track_count;

impl MixView {
    fn render_cover(&self, theme: &DerivedTheme) -> AnyElement {
        let is_radio = self.is_track_radio();
        match self.image() {
            Some(image) => div()
                .relative()
                .size_full()
                .child(TidalImage::new(Some(image), ImageKind::Album).rounded(px(8.)))
                .when(is_radio, |this| {
                    this.child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(rgba(0x0000004d))
                            .child(
                                svg()
                                    .path("icons/radio.svg")
                                    .size(px(64.))
                                    .text_color(rgba(0xffffffcc)),
                            ),
                    )
                })
                .into_any_element(),
            None => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path(if is_radio {
                            "icons/radio.svg"
                        } else {
                            "icons/music.svg"
                        })
                        .size(px(56.))
                        .text_color(if is_radio {
                            theme.accent
                        } else {
                            theme.text_faint
                        }),
                )
                .into_any_element(),
        }
    }

    pub(super) fn render_header(
        &self,
        data: &MixData,
        theme: &DerivedTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_radio = self.is_track_radio();
        let seed = self.seed_artist(&data.tracks).filter(|_| is_radio);
        let total: u32 = data.tracks.iter().map(|track| track.duration).sum();
        let mut count = format_track_count(data.tracks.len());
        if total > 0 {
            count.push_str(&format!(" ({})", format_total_duration(total)));
        }
        let subtitle = self.subtitle();
        let seed_picture = data
            .tracks
            .first()
            .and_then(|track| {
                track
                    .artists
                    .as_ref()
                    .and_then(|artists| artists.first())
                    .or(track.artist.as_ref())
            })
            .and_then(|artist| artist.picture.as_deref())
            .or(self.info.artist_picture.as_deref())
            .and_then(|id| to_tidal_artist_image_url(id, 160));
        let buttons = render_source_buttons(
            "mix",
            (self.source_kind(), &self.mix_id),
            &self.player,
            cx,
            |this: &mut Self, cx| this.play(None, false, cx),
            |this: &mut Self, cx| this.play(None, true, cx),
        );
        let actions = render_action_buttons(
            vec![
                ActionButton::add_to_library(self.heart_target(), cx),
                ActionButton::share(format!("https://tidal.com/mix/{}", self.mix_id)),
                ActionButton::more(MenuTarget::Media(self.resolve_media_target())),
            ],
            theme,
        );
        let mut details = Vec::new();
        match (seed, subtitle) {
            (Some(seed), _) => details.push(
                div()
                    .mt_2()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .text_size(px(14.))
                    .when_some(seed_picture, |this, picture| {
                        this.child(
                            div()
                                .size(px(24.))
                                .flex_shrink_0()
                                .rounded_full()
                                .overflow_hidden()
                                .bg(theme.bg_surface_hover)
                                .child(TidalImage::new(Some(picture), ImageKind::Artist).circle()),
                        )
                    })
                    .child(
                        render_artist_links("mix-seed", &[seed], "", theme, cx)
                            .font_weight(TypeRole::TitleSmall.emphasized_weight())
                            .text_color(theme.text_primary),
                    )
                    .into_any_element(),
            ),
            (None, Some(subtitle)) => details.push(
                div()
                    .mt_2()
                    .max_w(px(800.))
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .text_color(theme.text_muted)
                    .text_ellipsis()
                    .line_clamp(2)
                    .child(subtitle)
                    .into_any_element(),
            ),
            (None, None) => {}
        }
        details.push(
            div()
                .mt_2()
                .text_size(px(12.))
                .text_color(theme.text_muted)
                .child(count)
                .into_any_element(),
        );
        DetailHeader::new(
            render_cover_box(self.render_cover(theme), theme).into_any_element(),
            if is_radio { "Track Radio" } else { "Mix" },
            self.title(),
            buttons.into_any_element(),
            theme,
        )
        .with_measured_size(self.header_size.clone())
        .banner(render_cover_banner(
            self.image().map(|url| to_low_resolution_url(&url).into()),
            BannerVariant::Blur,
            theme,
            window,
            cx,
        ))
        .actions(actions)
        .details(details)
        .into_any_element()
    }
}
