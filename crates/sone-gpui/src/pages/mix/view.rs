use super::{MixData, MixView};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_artist_image_url, ImageKind, TidalImage};
use crate::format::format_total_duration;
use crate::library::track_rows::{
    render_track_header, render_track_row, RowContent, RowPlayback, TrackColumns,
};
use crate::navigation::{AppView, ViewSelected};
use crate::pages::banner::{low_resolution_url, render_cover_banner, BannerVariant};
use crate::pages::controls::{
    copy_share_link, render_action_buttons, render_source_buttons, ActionButton,
};
use crate::pages::detail::{
    render_cover_box, render_detail_row, render_detail_skeleton, render_detail_title,
    render_go_back, render_load_failure,
};
use crate::pages::links::render_artist_links;
use crate::pages::loading::LoadState;
use crate::pages::not_found::render_not_found_content;
use crate::pages::page::{page_container, page_root};
use crate::pages::text::format_track_count;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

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

    fn render_header(&self, data: &MixData, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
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
        page_container().relative().child(render_detail_row(
            render_cover_box(self.render_cover(theme), theme),
            render_detail_title(
                if is_radio { "Track Radio" } else { "Mix" },
                self.title(),
                theme,
            )
            .map(|this| match (seed, subtitle) {
                (Some(seed), _) => this.child(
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
                                    .child(
                                        TidalImage::new(Some(picture), ImageKind::Artist).circle(),
                                    ),
                            )
                        })
                        .child(
                            render_artist_links("mix-seed", &[seed], "", theme, cx)
                                .font_weight(TypeRole::TitleSmall.emphasized_weight())
                                .text_color(theme.text_primary),
                        ),
                ),
                (None, Some(subtitle)) => this.child(
                    div()
                        .mt_2()
                        .max_w(px(800.))
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .text_color(theme.text_muted)
                        .line_clamp(2)
                        .child(subtitle),
                ),
                (None, None) => this,
            })
            .child(
                div()
                    .mt_2()
                    .text_size(px(12.))
                    .text_color(theme.text_muted)
                    .child(count),
            ),
        ))
    }

    fn render_controls(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let share = format!("https://tidal.com/mix/{}", self.mix_id);
        let source_id = self.source_id();
        page_container().child(
            div()
                .px_8()
                .py_5()
                .flex()
                .items_center()
                .justify_between()
                .child(render_source_buttons(
                    "mix",
                    &source_id,
                    &self.player,
                    theme,
                    cx,
                    |this: &mut Self, cx| this.play(None, false, cx),
                    |this: &mut Self, cx| this.play(None, true, cx),
                ))
                .child(render_action_buttons(
                    vec![
                        ActionButton {
                            icon: "icons/heart.svg",
                            label: "Add",
                            is_active: false,
                        },
                        ActionButton {
                            icon: "icons/share.svg",
                            label: "Share",
                            is_active: false,
                        },
                        ActionButton {
                            icon: "icons/ellipsis.svg",
                            label: "More",
                            is_active: false,
                        },
                    ],
                    theme,
                    cx,
                    move |_, cx| copy_share_link(share.clone(), cx),
                )),
        )
    }

    fn render_tracks(&self, data: &MixData, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let is_radio = self.is_track_radio();
        let player = self.player.read(cx);
        let current_id = player.current_track().map(|track| track.id);
        let is_playing = player.is_playing();
        let is_this_source = player
            .source()
            .is_some_and(|source| source.id == self.source_id());
        let mut list = div().px_8().pb_8();
        if data.tracks.is_empty() {
            return page_container().child(
                list.py_16().text_center().child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .child(
                            svg()
                                .path(if is_radio {
                                    "icons/radio.svg"
                                } else {
                                    "icons/music.svg"
                                })
                                .size(px(48.))
                                .mb_4()
                                .text_color(theme.text_disabled),
                        )
                        .child(
                            div()
                                .mb_2()
                                .text_size(px(18.))
                                .font_weight(TypeRole::TitleMedium.emphasized_weight())
                                .text_color(theme.text_primary)
                                .child(if is_radio {
                                    "No radio tracks found"
                                } else {
                                    "This mix is empty"
                                }),
                        )
                        .child(div().text_size(px(14.)).text_color(theme.text_muted).child(
                            if is_radio {
                                "We couldn't find similar tracks for this track."
                            } else {
                                "No tracks found in this mix."
                            },
                        ))
                        .child(render_go_back(theme, cx).mt_4()),
                ),
            );
        }
        list = list.child(render_track_header(TrackColumns::PLAYLIST, theme));
        for (index, track) in data.tracks.iter().enumerate() {
            let is_active = is_this_source && current_id == Some(track.id);
            let track_id = track.id;
            list = list.child(render_track_row(
                RowContent::new(index, track),
                TrackColumns::PLAYLIST,
                RowPlayback {
                    is_active,
                    is_playing_here: is_active && is_playing,
                },
                theme,
                cx,
                move |this: &mut Self, _, _, cx| this.play(Some(track_id), false, cx),
            ));
        }
        page_container().child(list)
    }
}

impl Render for MixView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        match &self.state {
            LoadState::Loading => render_detail_skeleton(&theme).into_any_element(),
            LoadState::Failed(error) if error.is_not_found() => page_root(&theme)
                .h_full()
                .child(render_not_found_content(
                    &theme,
                    cx.listener(|_, _, _, cx| cx.emit(ViewSelected(AppView::Home))),
                ))
                .into_any_element(),
            LoadState::Failed(error) => {
                let message = error.message.clone();
                let (icon, title) = if self.is_track_radio() {
                    ("icons/radio.svg", "Couldn't load track radio")
                } else {
                    ("icons/music.svg", "Couldn't load mix")
                };
                render_load_failure(icon, title, &message, &theme, cx).into_any_element()
            }
            LoadState::Ready(data) => page_root(&theme)
                .child(
                    div()
                        .relative()
                        .child(render_cover_banner(
                            self.image().map(|url| low_resolution_url(&url).into()),
                            BannerVariant::Blur,
                            &theme,
                            cx,
                        ))
                        .child(self.render_header(data, &theme, cx))
                        .child(self.render_controls(&theme, cx)),
                )
                .child(self.render_tracks(data, &theme, cx))
                .into_any_element(),
        }
    }
}
