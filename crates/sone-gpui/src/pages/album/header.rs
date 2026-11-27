use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sone_store::OfflineCollection;

use super::{AlbumData, AlbumView};
use crate::appearance::{render_tracked_text, DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_artist_image_url, to_tidal_image_url, ImageKind, TidalImage};
use crate::format::format_total_duration;
use crate::menu::{MediaTarget, MenuTarget};
use crate::offline::DownloadToggle;
use crate::pages::banner::{render_cover_banner, BannerVariant};
use crate::pages::controls::{render_action_buttons, render_source_buttons, ActionButton};
use crate::pages::detail::render_cover_box;
use crate::pages::detail_header::DetailHeader;
use crate::pages::json::JsonExt;
use crate::pages::links::{parse_artist_refs, render_artist_links};
use crate::pages::loading::LoadState;
use crate::pages::text::{format_track_count, release_year, resolve_quality_tier};
use crate::playback::is_video;
use crate::player_bar::quality_badge::QualityTier;

fn render_quality_pill(
    label: &'static str,
    tier: QualityTier,
    theme: &DerivedTheme,
) -> impl IntoElement {
    let background = match tier {
        QualityTier::Max => theme.accent.alpha(0.2),
        QualityTier::HiFi => theme.accent.alpha(0.15),
        QualityTier::High => theme.bg_button_hover.alpha(0.4),
    };
    div()
        .px_2()
        .py(px(2.))
        .rounded(px(4.))
        .bg(background)
        .text_size(px(10.))
        .line_height(px(10.))
        .font_weight(TypeRole::LabelSmall.emphasized_weight())
        .text_color(theme.text_primary)
        .child(render_tracked_text(label, 10., 0.05))
}

impl AlbumView {
    pub(super) fn render_header(
        &self,
        data: &AlbumData,
        theme: &DerivedTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let album = &data.album;
        let cover = album.text("cover").filter(|cover| !cover.is_empty());
        let artists = parse_artist_refs(album);
        let artist_picture = album
            .list("artists")
            .first()
            .and_then(|artist| artist.text("picture"))
            .or_else(|| {
                album
                    .object("artist")
                    .and_then(|artist| artist.text("picture"))
            })
            .and_then(|id| to_tidal_artist_image_url(id, 160));
        let total_duration: u32 = data.tracks.iter().map(|track| track.duration).sum();
        let duration = album
            .count("duration")
            .map(|d| d as u32)
            .unwrap_or(total_duration);
        let track_count = album.count("numberOfTracks");
        let year = album
            .text("releaseDate")
            .and_then(release_year)
            .map(str::to_string);
        let tags: Vec<&str> = album
            .object("mediaMetadata")
            .map(|meta| {
                meta.list("tags")
                    .iter()
                    .filter_map(|tag| tag.as_str())
                    .collect()
            })
            .unwrap_or_default();
        let badge = resolve_quality_tier(&tags, album.text("audioQuality"));
        let is_ai = album.flag("ai") == Some(true);
        let album_id = self.album_id;
        let source_id = album_id.to_string();
        let buttons = render_source_buttons(
            "album",
            ("album", &source_id),
            &self.player,
            cx,
            |this: &mut Self, cx| this.play(None, false, cx),
            |this: &mut Self, cx| this.play(None, true, cx),
        );
        let actions = div()
            .flex()
            .items_end()
            .gap_6()
            .child(render_action_buttons(
                vec![ActionButton::add_to_library(self.heart_target(), cx)],
                theme,
            ))
            .child(self.render_download())
            .child(render_action_buttons(
                vec![
                    ActionButton::share(format!("https://tidal.com/album/{album_id}")),
                    ActionButton::more(MenuTarget::Media(MediaTarget::Album {
                        album_id,
                        title: self.title(),
                    })),
                ],
                theme,
            ));
        let banner = data
            .album
            .text("cover")
            .and_then(|id| to_tidal_image_url(id, 1280));
        let art = TidalImage::new(
            cover.and_then(|id| to_tidal_image_url(id, 640)),
            ImageKind::Album,
        )
        .rounded(px(8.));
        let mut details = vec![div()
            .mt_2()
            .flex()
            .items_center()
            .gap_2()
            .min_w_0()
            .text_size(px(14.))
            .when_some(artist_picture, |this, picture| {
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
                render_artist_links("album-artist", &artists, "Unknown Artist", theme, cx)
                    .font_weight(TypeRole::TitleSmall.emphasized_weight())
                    .text_color(theme.text_primary),
            )
            .into_any_element()];
        if track_count.is_some() || duration > 0 {
            let mut text = String::new();
            if let Some(count) = track_count {
                text.push_str(&format_track_count(count as usize));
            }
            if duration > 0 {
                text.push_str(&format!(" ({})", format_total_duration(duration)));
            }
            details.push(
                div()
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .text_color(theme.text_muted)
                    .child(render_tracked_text(&text, 12., 0.025))
                    .into_any_element(),
            );
        }
        if year.is_some() || badge.is_some() || is_ai {
            details.push(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(12.))
                    .text_color(theme.text_muted)
                    .children(year)
                    .when(is_ai, |this| {
                        this.child(crate::library::track_list::render_ai_badge(theme))
                    })
                    .when_some(badge, |this, tier| {
                        this.child(render_quality_pill(tier.label(), tier, theme))
                    })
                    .into_any_element(),
            );
        }
        DetailHeader::new(
            render_cover_box(art.into_any_element(), theme).into_any_element(),
            "Album",
            self.title(),
            buttons.into_any_element(),
            theme,
        )
        .with_measured_size(self.header_size.clone())
        .banner(render_cover_banner(
            banner,
            BannerVariant::Dark,
            theme,
            window,
            cx,
        ))
        .actions(actions)
        .details(details)
        .into_any_element()
    }

    pub(super) fn render_download(&self) -> DownloadToggle {
        let track_ids = match &self.state {
            LoadState::Ready(data) => Some(
                data.tracks
                    .iter()
                    .filter(|track| !is_video(track))
                    .map(|track| track.id)
                    .collect(),
            ),
            _ => None,
        };
        DownloadToggle::for_header(
            OfflineCollection::Album(self.album_id),
            self.title(),
            track_ids,
        )
    }
}
