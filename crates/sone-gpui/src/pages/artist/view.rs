use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::data::format_fans;
use super::hero::{render_hero_background, HERO_HEIGHT};
use super::{ArtistView, SectionView};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::library::track_rows::{
    render_track_header, render_track_row, RowContent, RowPlayback, TrackColumns,
};
use crate::menu::{open_on_click, MediaTarget, MenuTarget};
use crate::navigation::{AppView, ViewSelected};
use crate::pages::controls::{copy_share_link, render_source_buttons};
use crate::pages::detail::render_load_failure;
use crate::pages::loading::LoadState;
use crate::pages::not_found::render_not_found_content;
use crate::pages::page::{render_page_container, render_page_root, render_titled_empty};
use crate::pages::skeleton::render_artist_skeleton;

const TRACK_PREVIEW_COUNT: usize = 10;

fn render_header_action(
    id: &'static str,
    icon: &'static str,
    label: &'static str,
    is_active: bool,
    theme: &DerivedTheme,
) -> Stateful<Div> {
    let color = if is_active {
        theme.accent
    } else {
        theme.text_secondary
    };
    let hover_text = theme.text_primary;
    div()
        .id(id)
        .debug_selector(|| id.to_string())
        .flex()
        .flex_col()
        .items_center()
        .gap(px(6.))
        .cursor_pointer()
        .text_color(color)
        .when(!is_active, |this| {
            this.hover(move |style| style.text_color(hover_text))
        })
        .child(svg().path(icon).size(px(22.)).text_color(color))
        .child(
            div()
                .text_size(px(11.))
                .line_height(px(16.5))
                .font_weight(TypeRole::LabelSmall.emphasized_weight())
                .child(label),
        )
}

impl ArtistView {
    fn render_hero(
        &mut self,
        window: &mut Window,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let hero = self.advance_failed_hero(window, cx);
        let LoadState::Ready(content) = &self.state else {
            return div();
        };
        let name = self.display_name();
        let fans = content
            .data
            .followers
            .filter(|count| *count > 0)
            .map(format_fans);
        let has_bio = !content.bio_preview.is_empty();
        let preview = content.bio_preview.clone();
        let has_radio = content.data.radio_mix_id.is_some();
        let share = format!("https://tidal.com/artist/{}", self.artist_id);
        let source_id = self.artist_id.to_string();
        let more_target = MenuTarget::Media(MediaTarget::Artist {
            artist_id: self.artist_id,
            name: name.clone(),
        });
        let follow = self.follow_target(&content.data);
        let is_followed = follow.is_favorite(cx);
        let controls = div()
            .mt(px(28.))
            .flex()
            .items_end()
            .justify_between()
            .gap_6()
            .child(render_source_buttons(
                "artist",
                ("artist", &source_id),
                &self.player,
                theme,
                cx,
                |this: &mut Self, cx| this.play_top_tracks(false, cx),
                |this: &mut Self, cx| this.play_top_tracks(true, cx),
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(28.))
                    .child(
                        render_header_action(
                            "artist-follow",
                            if is_followed {
                                "icons/check.svg"
                            } else {
                                "icons/plus.svg"
                            },
                            if is_followed { "Following" } else { "Follow" },
                            is_followed,
                            theme,
                        )
                        .on_click(move |_, _, cx| follow.toggle(cx)),
                    )
                    .when(has_radio, |this| {
                        this.child(
                            render_header_action(
                                "artist-radio",
                                "icons/radio.svg",
                                "Artist radio",
                                false,
                                theme,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.open_radio(cx))),
                        )
                    })
                    .child(
                        render_header_action(
                            "artist-share",
                            "icons/share.svg",
                            "Share",
                            false,
                            theme,
                        )
                        .on_click(
                            cx.listener(move |_, _, _, cx| copy_share_link(share.clone(), cx)),
                        ),
                    )
                    .child(
                        render_header_action(
                            "artist-more",
                            "icons/ellipsis.svg",
                            "More",
                            false,
                            theme,
                        )
                        .tooltip(|window, cx| Tooltip::new("More options").build(window, cx))
                        .on_click(open_on_click(more_target)),
                    ),
            );
        div()
            .relative()
            .w_full()
            .h(px(HERO_HEIGHT))
            .overflow_hidden()
            .flex()
            .items_end()
            .mb(px(34.))
            .child(render_hero_background(
                hero.and_then(|hero| hero.image),
                &self.hero_width,
                theme,
            ))
            .child(
                render_page_container().relative().w_full().child(
                    div()
                        .px_8()
                        .pb(px(23.))
                        .child(
                            div()
                                .max_w(px(820.))
                                .min_w_0()
                                .child(
                                    div()
                                        .pb(px(6.))
                                        .text_size(px(56.))
                                        .line_height(px(61.6))
                                        .font_weight(TypeRole::DisplayLarge.emphasized_weight())
                                        .text_color(theme.text_primary)
                                        .text_ellipsis()
                                        .line_clamp(2)
                                        .child(name),
                                )
                                .when_some(fans, |this, fans| {
                                    this.child(
                                        div()
                                            .mt_4()
                                            .text_size(px(14.))
                                            .line_height(px(21.))
                                            .font_weight(TypeRole::LabelLarge.emphasized_weight())
                                            .text_color(theme.text_secondary)
                                            .child(fans),
                                    )
                                })
                                .when(has_bio, |this| {
                                    this.child(
                                        div()
                                            .mt_2()
                                            .child(
                                                div()
                                                    .text_size(px(14.))
                                                    .line_height(px(21.))
                                                    .text_color(theme.text_muted)
                                                    .text_ellipsis()
                                                    .line_clamp(2)
                                                    .child(preview),
                                            )
                                            .child(
                                                div()
                                                    .id("artist-read-more")
                                                    .debug_selector(|| "artist-read-more".into())
                                                    .mt(px(3.))
                                                    .text_size(px(13.))
                                                    .line_height(px(19.5))
                                                    .font_weight(
                                                        TypeRole::LabelLarge.emphasized_weight(),
                                                    )
                                                    .text_color(theme.text_primary)
                                                    .cursor_pointer()
                                                    .hover(|style| style.underline())
                                                    .child("Read more")
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.is_bio_open = true;
                                                        cx.notify();
                                                    })),
                                            ),
                                    )
                                }),
                        )
                        .child(controls),
                ),
            )
    }

    fn render_track_section(
        &self,
        section: usize,
        title: &str,
        has_view_all: bool,
        tracks: &[tidal_client::tidal_api::TidalTrack],
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let player = self.player.read(cx);
        let current_id = player.current_track().map(|track| track.id);
        let is_playing = player.is_playing();
        let is_this_source = player
            .source()
            .is_some_and(|source| source.is_from("artist", &self.artist_id.to_string()));
        let columns = TrackColumns {
            has_cover: true,
            has_artist: false,
            has_album: true,
            has_date_added: false,
            is_album_numbered: false,
            row_height: Some(60.),
        };
        let artist_id = self.artist_id;
        let name = self.display_name();
        let mut list = div()
            .flex()
            .flex_col()
            .child(render_track_header(columns, theme));
        for (index, track) in tracks.iter().take(TRACK_PREVIEW_COUNT).enumerate() {
            let is_active = is_this_source && current_id == Some(track.id);
            let track_id = track.id;
            list = list.child(render_track_row(
                RowContent::new(index, track),
                columns,
                RowPlayback {
                    player: self.player.clone(),
                    is_active,
                    is_playing_here: is_active && is_playing,
                },
                theme,
                cx,
                move |this: &mut Self, _, _, cx| this.play_section_track(section, track_id, cx),
            ));
        }
        let hover_text = theme.text_primary;
        div()
            .px_8()
            .pb_6()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .mb_4()
                    .child(
                        div()
                            .text_size(px(22.))
                            .line_height(px(28.))
                            .font_weight(TypeRole::TitleLarge.emphasized_weight())
                            .text_color(theme.text_primary)
                            .child(title.to_string()),
                    )
                    .when(has_view_all, |this| {
                        this.child(
                            div()
                                .id(("artist-tracks-view-all", section))
                                .px_3()
                                .py(px(6.))
                                .text_size(px(13.))
                                .font_weight(TypeRole::LabelLarge.emphasized_weight())
                                .text_color(theme.text_muted)
                                .cursor_pointer()
                                .hover(move |style| style.text_color(hover_text))
                                .child("View all")
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.emit(ViewSelected(AppView::ArtistTracks {
                                        artist_id,
                                        artist_name: name.clone(),
                                    }))
                                })),
                        )
                    }),
            )
            .child(list)
    }
}

impl Render for ArtistView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        match &self.state {
            LoadState::Loading => return render_artist_skeleton(&theme).into_any_element(),
            LoadState::Failed(error) if error.is_not_found() => {
                return render_page_root(&theme)
                    .h_full()
                    .child(render_not_found_content(
                        &theme,
                        cx.listener(|_, _, _, cx| cx.emit(ViewSelected(AppView::Home))),
                    ))
                    .into_any_element()
            }
            LoadState::Failed(error) => {
                let message = error.message.clone();
                return render_load_failure(
                    "icons/user.svg",
                    "Couldn't load artist",
                    &message,
                    &theme,
                    cx,
                )
                .into_any_element();
            }
            LoadState::Ready(_) => {}
        }
        let hero = self.render_hero(window, &theme, cx);
        let LoadState::Ready(content) = &self.state else {
            return div().into_any_element();
        };
        let mut sections = Vec::new();
        for (index, section) in content.sections.iter().enumerate() {
            match section {
                SectionView::Tracks {
                    title,
                    has_view_all,
                    tracks,
                } => sections.push(
                    self.render_track_section(index, title, *has_view_all, tracks, &theme, cx)
                        .into_any_element(),
                ),
                SectionView::Cards(row) => sections.push(row.clone().into_any_element()),
            }
        }
        let is_empty = content.sections.is_empty() && content.top_tracks.is_empty();
        let modal = (self.is_bio_open && !content.bio.is_empty())
            .then(|| self.render_bio_modal(content, window, &theme, cx));
        render_page_root(&theme)
            .child(hero)
            .child(
                render_page_container()
                    .children(sections)
                    .when(is_empty, |this| {
                        this.child(
                            render_titled_empty(
                                Some("icons/user.svg"),
                                "No content available",
                                "This artist doesn't have any tracks or albums yet.",
                                &theme,
                            )
                            .debug_selector(|| "artist-empty".into())
                            .px_8(),
                        )
                    }),
            )
            .children(modal)
            .into_any_element()
    }
}
