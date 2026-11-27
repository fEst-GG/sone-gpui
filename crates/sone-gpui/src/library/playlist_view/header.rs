use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::PlaylistView;
use crate::appearance::{render_tracked_text, DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::format::format_total_duration;
use crate::library::track_list::HEADER_HEIGHT;
use crate::navigation::{format_playlist_count, resolve_creator_name};
use crate::pages::banner::{render_cover_banner, BannerVariant};
use crate::pages::controls::render_source_buttons;
use crate::pages::detail::render_cover_box;
use crate::pages::detail_header::{ControlSet, DetailHeader, HeaderMetrics};

const LONG_DESCRIPTION_LENGTH: usize = 120;

impl PlaylistView {
    pub(super) fn render_header(
        &self,
        theme: &DerivedTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let metrics = HeaderMetrics::PLAYLIST.resolve(cx);
        let cover = self.cover_url();
        let buttons = self.render_buttons("playlist", cx).relative().top(px(1.));
        let art = render_cover_box(
            TidalImage::new(cover.clone(), ImageKind::Playlist)
                .rounded(px(8.))
                .into_any_element(),
            theme,
        );
        let header = DetailHeader::new(
            art.into_any_element(),
            "Playlist",
            self.playlist.title.clone(),
            buttons.into_any_element(),
            theme,
        )
        .metrics(metrics);
        let header = match metrics.is_stacked() {
            true => header.with_measured_size(self.header_size.clone()),
            false => header.height(metrics.measure_height(HEADER_HEIGHT, 0.)),
        };
        header
            .banner(render_cover_banner(
                cover,
                BannerVariant::Blur,
                theme,
                window,
                cx,
            ))
            .actions(self.render_actions(ControlSet::All, theme, cx))
            .details(self.render_details(theme))
            .into_any_element()
    }

    pub(super) fn cover_url(&self) -> Option<SharedString> {
        let image = self.playlist.image.as_deref();
        image.and_then(|id| to_tidal_image_url(id, 640))
    }

    pub(super) fn render_buttons(&self, prefix: &'static str, cx: &mut Context<Self>) -> Div {
        render_source_buttons(
            prefix,
            ("playlist", &self.playlist.uuid),
            &self.player,
            cx,
            |this: &mut Self, cx| this.play_first(cx),
            |this: &mut Self, cx| this.play_shuffled(cx),
        )
    }

    fn render_details(&self, theme: &DerivedTheme) -> Vec<AnyElement> {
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
        let mut details = Vec::new();
        if let Some(creator) = creator {
            details.push(
                div()
                    .mt(px(9.))
                    .text_size(px(14.))
                    .line_height(px(21.))
                    .font_weight(TypeRole::TitleSmall.emphasized_weight())
                    .text_color(theme.text_primary)
                    .truncate()
                    .child(creator)
                    .into_any_element(),
            );
        }
        if let Some(description) = description {
            details.push(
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
                    })
                    .into_any_element(),
            );
        }
        details.push(
            div()
                .mt(px(8.))
                .text_size(px(12.))
                .line_height(px(18.))
                .font_weight(TypeRole::LabelMedium.weight())
                .text_color(theme.text_muted)
                .child(render_tracked_text(&count.to_uppercase(), 12., 0.025))
                .into_any_element(),
        );
        details
    }
}
