use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::PlaylistView;
use crate::appearance::{cover_glow, render_tracked_text, DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::format::format_total_duration;
use crate::library::track_list::{render_page_column, HEADER_HEIGHT};
use crate::navigation::{format_playlist_count, resolve_creator_name};
use crate::pages::banner::{render_cover_banner, BannerVariant};
use crate::pages::controls::render_source_buttons;

const LONG_DESCRIPTION_LENGTH: usize = 120;

impl PlaylistView {
    pub(super) fn render_header(
        &self,
        theme: &DerivedTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let cover = self
            .playlist
            .image
            .as_deref()
            .and_then(|id| to_tidal_image_url(id, 640));
        div()
            .relative()
            .w_full()
            .h(px(HEADER_HEIGHT))
            .child(render_cover_banner(
                cover,
                BannerVariant::Blur,
                theme,
                window,
                cx,
            ))
            .child(
                render_page_column()
                    .h_full()
                    .child(self.render_summary(theme))
                    .child(self.render_controls(theme, cx)),
            )
            .into_any_element()
    }

    fn render_summary(&self, theme: &DerivedTheme) -> Div {
        let creator = if self.is_user_playlist {
            Some("You".to_string())
        } else {
            resolve_creator_name(&self.playlist)
        };
        let track_count = if self.is_loading {
            self.playlist.number_of_tracks
        } else {
            Some(self.tracks.len() as u32)
        };
        let count = format_playlist_count(track_count, self.playlist.number_of_videos);
        let count = match self.playlist.duration.filter(|duration| *duration > 0) {
            Some(duration) => format!("{count} ({})", format_total_duration(duration)),
            None => count,
        };
        let description = self.playlist.description.clone();
        let is_long_description = description
            .as_ref()
            .is_some_and(|text| text.chars().count() > LONG_DESCRIPTION_LENGTH);
        div()
            .px_8()
            .pt(px(33.))
            .pb(px(33.))
            .flex()
            .items_end()
            .gap(px(28.))
            .child(
                div()
                    .size(px(232.))
                    .flex_shrink_0()
                    .rounded_lg()
                    .overflow_hidden()
                    .bg(theme.bg_surface_hover)
                    .shadow(cover_glow())
                    .child(
                        TidalImage::new(
                            self.playlist
                                .image
                                .as_deref()
                                .and_then(|id| to_tidal_image_url(id, 640)),
                            ImageKind::Playlist,
                        )
                        .rounded(px(8.)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .pb_1()
                    .min_w_0()
                    .max_h(px(232.))
                    .overflow_hidden()
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(18.))
                            .font_weight(TypeRole::LabelMedium.emphasized_weight())
                            .text_color(theme.text_secondary)
                            .child(render_tracked_text("PLAYLIST", 12., 0.1)),
                    )
                    .child(
                        div()
                            .mt(px(-1.))
                            .text_size(px(42.))
                            .line_height(px(52.5))
                            .font_weight(TypeRole::DisplayMedium.emphasized_weight())
                            .text_color(theme.text_primary)
                            .text_ellipsis()
                            .line_clamp(2)
                            .child(self.playlist.title.clone()),
                    )
                    .when_some(creator, |this, creator| {
                        this.child(
                            div()
                                .mt(px(9.))
                                .text_size(px(14.))
                                .line_height(px(21.))
                                .font_weight(TypeRole::TitleSmall.emphasized_weight())
                                .text_color(theme.text_primary)
                                .truncate()
                                .child(creator),
                        )
                    })
                    .when_some(description, |this, description| {
                        this.child(
                            div()
                                .mt_1()
                                .max_w(px(800.))
                                .child(
                                    div()
                                        .text_size(px(14.))
                                        .line_height(px(21.))
                                        .font_weight(TypeRole::BodyMedium.weight())
                                        .text_color(theme.text_muted)
                                        .text_ellipsis()
                                        .line_clamp(2)
                                        .child(description),
                                )
                                .when(is_long_description, |this| {
                                    this.child(
                                        div()
                                            .mt(px(2.))
                                            .text_size(px(13.))
                                            .line_height(px(24.))
                                            .font_weight(TypeRole::LabelLarge.emphasized_weight())
                                            .text_color(theme.text_primary)
                                            .child("Read more"),
                                    )
                                }),
                        )
                    })
                    .child(
                        div()
                            .mt(px(8.))
                            .text_size(px(12.))
                            .line_height(px(18.))
                            .font_weight(TypeRole::LabelMedium.weight())
                            .text_color(theme.text_muted)
                            .child(render_tracked_text(&count.to_uppercase(), 12., 0.025)),
                    ),
            )
    }

    fn render_controls(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        div()
            .px_8()
            .pt(px(18.))
            .pb(px(25.))
            .flex()
            .items_center()
            .justify_between()
            .child(
                render_source_buttons(
                    "playlist",
                    ("playlist", &self.playlist.uuid),
                    &self.player,
                    theme,
                    cx,
                    |this: &mut Self, cx| this.play_first(cx),
                    |this: &mut Self, cx| this.play_shuffled(cx),
                )
                .relative()
                .top(px(1.)),
            )
            .child(self.render_actions(theme, cx))
    }
}
