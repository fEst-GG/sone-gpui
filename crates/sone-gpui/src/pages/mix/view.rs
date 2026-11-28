use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{MixData, MixView};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::library::track_rows::{
    render_track_header, render_track_row, RowContent, RowPlayback, TrackColumns,
};
use crate::navigation::{AppView, ViewSelected};
use crate::pages::detail::{render_go_back, render_load_failure};
use crate::pages::detail_header::{is_scrolled_under, render_collapse_probe};
use crate::pages::loading::LoadState;
use crate::pages::not_found::render_not_found_content;
use crate::pages::page::{page_side_padding, render_page_container, render_page_root};
use crate::pages::skeleton::{render_detail_skeleton, DetailKind};

impl MixView {
    fn render_tracks(&self, data: &MixData, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let is_radio = self.is_track_radio();
        let player = self.player.read(cx);
        let current_id = player.current_track().map(|track| track.id);
        let is_playing = player.is_playing();
        let is_this_source = player
            .source()
            .is_some_and(|source| source.is_from(self.source_kind(), &self.mix_id));
        let mut list = div().px(page_side_padding(cx)).pb_8();
        if data.tracks.is_empty() {
            return render_page_container().child(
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
                        .child(div().mt_4().child(render_go_back(cx))),
                ),
            );
        }
        list = list.child(render_track_header(TrackColumns::PLAYLIST, theme, cx));
        for (index, track) in data.tracks.iter().enumerate() {
            let is_active = is_this_source && current_id == Some(track.id);
            let track_id = track.id;
            let row = render_track_row(
                RowContent::new(index, track),
                TrackColumns::PLAYLIST,
                RowPlayback {
                    player: self.player.clone(),
                    is_active,
                    is_playing_here: is_active && is_playing,
                },
                theme,
                cx,
                move |this: &mut Self, _, _, cx| this.play(Some(track_id), false, cx),
            );
            list = list.child(
                self.focus
                    .render_centered_row(row, track_id, &self.scroll.0, theme),
            );
        }
        render_page_container()
            .relative()
            .child(list)
            .child(self.tracks_size.probe())
    }
}

impl Render for MixView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        match &self.state {
            LoadState::Loading => {
                render_detail_skeleton(DetailKind::Mix, &theme, cx).into_any_element()
            }
            LoadState::Failed(error) if error.is_not_found() => render_page_root(&theme)
                .h_full()
                .child(render_not_found_content(
                    cx.listener(|_, _, _, cx| cx.emit(ViewSelected(AppView::Home))),
                ))
                .into_any_element(),
            LoadState::Failed(error) => {
                let message = error.message.clone();
                let title = if self.is_track_radio() {
                    "Couldn't load track radio"
                } else {
                    "Couldn't load mix"
                };
                render_load_failure(title, &message, &theme, cx, |this, cx| this.retry(cx))
                    .into_any_element()
            }
            LoadState::Ready(data) => {
                let header_height = self.header_size.get().map(|size| f32::from(size.height));
                let is_collapsed =
                    header_height.is_some_and(|height| is_scrolled_under(&self.scroll.0, height));
                render_page_root(&theme)
                    .relative()
                    .child(self.render_header(data, &theme, window, cx))
                    .child(self.render_tracks(data, &theme, cx))
                    .when_some(header_height.filter(|_| is_collapsed), |this, height| {
                        this.child(self.render_sticky_header(height, &theme, cx))
                    })
                    .children(header_height.map(|height| {
                        render_collapse_probe(
                            &self.scroll.0,
                            height,
                            is_collapsed,
                            self.scroll.0.offset().y,
                        )
                    }))
                    .into_any_element()
            }
        }
    }
}
