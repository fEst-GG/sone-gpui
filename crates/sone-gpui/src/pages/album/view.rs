use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sone_store::OfflineCollection;

use super::{AlbumData, AlbumView};
use crate::appearance::{render_tracked_text, DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_artist_image_url, to_tidal_image_url, ImageKind, TidalImage};
use crate::format::format_total_duration;
use crate::library::track_rows::{
    render_track_header, render_track_row, RowContent, RowPlayback, TrackColumns,
};
use crate::menu::{MediaTarget, MenuTarget};
use crate::navigation::{AppView, ViewSelected};
use crate::offline::DownloadToggle;
use crate::pages::banner::{render_cover_banner, BannerVariant};
use crate::pages::controls::{render_action_buttons, render_source_buttons, ActionButton};
use crate::pages::detail::{render_cover_box, render_detail_title, render_load_failure};
use crate::pages::json::JsonExt;
use crate::pages::links::{parse_artist_refs, render_artist_links};
use crate::pages::loading::LoadState;
use crate::pages::not_found::render_not_found_content;
use crate::pages::page::{render_page_container, render_page_root};
use crate::pages::skeleton::{render_detail_skeleton, DetailKind};
use crate::pages::text::{
    format_long_release_date, format_track_count, release_year, resolve_quality_tier,
};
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
    fn render_header(&self, data: &AlbumData, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let album = &data.album;
        let title = self.title();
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
        render_page_container().relative().child(
            div()
                .px_8()
                .pb_8()
                .pt_8()
                .flex()
                .items_end()
                .gap(px(28.))
                .relative()
                .child(render_cover_box(
                    TidalImage::new(
                        cover.and_then(|id| to_tidal_image_url(id, 640)),
                        ImageKind::Album,
                    )
                    .rounded(px(8.))
                    .into_any_element(),
                    theme,
                ))
                .child(
                    render_detail_title("Album", title, theme)
                        .child(
                            div()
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
                                            .child(
                                                TidalImage::new(Some(picture), ImageKind::Artist)
                                                    .circle(),
                                            ),
                                    )
                                })
                                .child(
                                    render_artist_links(
                                        "album-artist",
                                        &artists,
                                        "Unknown Artist",
                                        theme,
                                        cx,
                                    )
                                    .font_weight(TypeRole::TitleSmall.emphasized_weight())
                                    .text_color(theme.text_primary),
                                ),
                        )
                        .when(track_count.is_some() || duration > 0, |this| {
                            let mut text = String::new();
                            if let Some(count) = track_count {
                                text.push_str(&format_track_count(count as usize));
                            }
                            if duration > 0 {
                                text.push_str(&format!(" ({})", format_total_duration(duration)));
                            }
                            this.child(
                                div()
                                    .text_size(px(12.))
                                    .line_height(px(18.))
                                    .text_color(theme.text_muted)
                                    .child(render_tracked_text(&text, 12., 0.025)),
                            )
                        })
                        .when(year.is_some() || badge.is_some() || is_ai, |this| {
                            this.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .text_size(px(12.))
                                    .text_color(theme.text_muted)
                                    .children(year)
                                    .when(is_ai, |this| {
                                        this.child(crate::library::track_list::render_ai_badge(
                                            theme,
                                        ))
                                    })
                                    .when_some(badge, |this, tier| {
                                        this.child(render_quality_pill(tier.label(), tier, theme))
                                    }),
                            )
                        }),
                ),
        )
    }

    fn render_controls(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let source_id = self.album_id.to_string();
        let album_id = self.album_id;
        render_page_container().child(
            div()
                .px_8()
                .py_5()
                .flex()
                .items_center()
                .justify_between()
                .child(render_source_buttons(
                    "album",
                    ("album", &source_id),
                    &self.player,
                    theme,
                    cx,
                    |this: &mut Self, cx| this.play(None, false, cx),
                    |this: &mut Self, cx| this.play(None, true, cx),
                ))
                .child(
                    div()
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
                        )),
                ),
        )
    }

    fn render_download(&self) -> DownloadToggle {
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

    fn render_tracks(&self, data: &AlbumData, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let player = self.player.read(cx);
        let current_id = player.current_track().map(|track| track.id);
        let is_playing = player.is_playing();
        let is_this_source = player
            .source()
            .is_some_and(|source| source.is_from("album", &self.album_id.to_string()));
        let mut volumes: Vec<(u32, Vec<usize>)> = Vec::new();
        for (index, track) in data.tracks.iter().enumerate() {
            let volume = track.volume_number.unwrap_or(1);
            match volumes.iter_mut().find(|(number, _)| *number == volume) {
                Some((_, indices)) => indices.push(index),
                None => volumes.push((volume, vec![index])),
            }
        }
        let is_multi_volume = volumes.len() > 1;
        let mut list = div().flex().flex_col().px_8().pt_4().pb_2();
        for (volume, indices) in volumes {
            if is_multi_volume {
                list = list.child(
                    div()
                        .mb_2()
                        .when(volume > 1, |this| this.mt_6())
                        .text_size(px(16.))
                        .font_weight(TypeRole::TitleMedium.emphasized_weight())
                        .text_color(theme.text_primary)
                        .child(format!("Volume {volume}")),
                );
            }
            list = list.child(render_track_header(TrackColumns::ALBUM, theme));
            for index in indices {
                let track = &data.tracks[index];
                let is_active = is_this_source && current_id == Some(track.id);
                let track_id = track.id;
                let row = render_track_row(
                    RowContent::new(index, track),
                    TrackColumns::ALBUM,
                    RowPlayback {
                        player: self.player.clone(),
                        is_active,
                        is_playing_here: is_active && is_playing,
                    },
                    theme,
                    cx,
                    move |this: &mut Self, _, _, cx| this.play(Some(track_id), false, cx),
                );
                list = list.child(self.render_highlighted_row(row, track_id, theme));
            }
        }
        render_page_container().child(list)
    }

    fn render_footer(&self, data: &AlbumData, theme: &DerivedTheme) -> Div {
        let total: u32 = data.tracks.iter().map(|track| track.duration).sum();
        let release = data
            .album
            .text("releaseDate")
            .filter(|date| !date.is_empty());
        let mut line = String::new();
        if let Some(date) = release {
            line.push_str(&format!("{} \u{2022} ", format_long_release_date(date)));
        }
        line.push_str(&format_track_count(data.tracks.len()));
        if total > 0 {
            line.push_str(&format!(" ({})", format_total_duration(total)));
        }
        render_page_container().child(
            div()
                .px_8()
                .pt_4()
                .pb_8()
                .text_color(theme.text_disabled)
                .child(div().text_size(px(13.)).child(line))
                .when_some(data.copyright.clone(), |this, copyright| {
                    this.child(
                        div()
                            .mt_1()
                            .text_size(px(12.))
                            .child(copyright.to_uppercase()),
                    )
                }),
        )
    }
}

impl Render for AlbumView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        match &self.state {
            LoadState::Loading => {
                render_detail_skeleton(DetailKind::Album, &theme).into_any_element()
            }
            LoadState::Failed(error) if error.is_not_found() => render_page_root(&theme)
                .h_full()
                .child(render_not_found_content(
                    &theme,
                    cx.listener(|_, _, _, cx| cx.emit(ViewSelected(AppView::Home))),
                ))
                .into_any_element(),
            LoadState::Failed(error) => {
                let message = error.message.clone();
                render_load_failure(
                    "icons/music.svg",
                    "Couldn't load album",
                    &message,
                    &theme,
                    cx,
                )
                .into_any_element()
            }
            LoadState::Ready(data) => {
                let cover = data
                    .album
                    .text("cover")
                    .and_then(|id| to_tidal_image_url(id, 1280));
                render_page_root(&theme)
                    .child(
                        div()
                            .relative()
                            .child(render_cover_banner(
                                cover,
                                BannerVariant::Dark,
                                &theme,
                                window,
                                cx,
                            ))
                            .child(self.render_header(data, &theme, cx))
                            .child(self.render_controls(&theme, cx)),
                    )
                    .child(self.render_tracks(data, &theme, cx))
                    .when(!data.tracks.is_empty(), |this| {
                        this.child(self.render_footer(data, &theme))
                    })
                    .child(render_page_container().children(data.sections.iter().cloned()))
                    .into_any_element()
            }
        }
    }
}
