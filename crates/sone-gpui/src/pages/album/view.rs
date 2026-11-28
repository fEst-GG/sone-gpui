use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{AlbumData, AlbumView};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::format::format_total_duration;
use crate::library::track_rows::{
    render_track_header, render_track_row, RowContent, RowPlayback, TrackColumns,
};
use crate::navigation::{AppView, ViewSelected};
use crate::pages::detail::render_load_failure;
use crate::pages::detail_header::{is_scrolled_under, render_collapse_probe};
use crate::pages::json::JsonExt;
use crate::pages::loading::LoadState;
use crate::pages::not_found::render_not_found_content;
use crate::pages::page::{page_side_padding, render_page_container, render_page_root};
use crate::pages::skeleton::{render_detail_skeleton, DetailKind};
use crate::pages::text::{format_long_release_date, format_track_count};

impl AlbumView {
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
        let render_volume_heading = |volume: u32| {
            div()
                .mb_2()
                .when(volume > 1, |this| this.mt_6())
                .text_size(px(16.))
                .font_weight(TypeRole::TitleMedium.emphasized_weight())
                .text_color(theme.text_primary)
                .child(format!("Volume {volume}"))
        };
        let first_volume = volumes.first().map(|(volume, _)| *volume);
        let mut list = div()
            .flex()
            .flex_col()
            .px(page_side_padding(cx))
            .pb_2()
            .child(
                div()
                    .relative()
                    .pt_4()
                    .when_some(first_volume.filter(|_| is_multi_volume), |this, volume| {
                        this.child(render_volume_heading(volume))
                    })
                    .child(self.leading_size.probe()),
            );
        for (position, (volume, indices)) in volumes.into_iter().enumerate() {
            if is_multi_volume && position > 0 {
                list = list.child(render_volume_heading(volume));
            }
            list = list.child(render_track_header(TrackColumns::ALBUM, theme, cx));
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
                list = list.child(self.focus.render_centered_row(
                    row,
                    track_id,
                    &self.scroll.0,
                    theme,
                ));
            }
        }
        render_page_container()
            .relative()
            .child(list)
            .child(self.tracks_size.probe())
    }

    fn render_footer(&self, data: &AlbumData, theme: &DerivedTheme, cx: &App) -> Div {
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
                .px(page_side_padding(cx))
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
                render_detail_skeleton(DetailKind::Album, &theme, cx).into_any_element()
            }
            LoadState::Failed(error) if error.is_not_found() => render_page_root(&theme)
                .h_full()
                .child(render_not_found_content(
                    cx.listener(|_, _, _, cx| cx.emit(ViewSelected(AppView::Home))),
                ))
                .into_any_element(),
            LoadState::Failed(error) => {
                let message = error.message.clone();
                render_load_failure("Couldn't load album", &message, &theme, cx, |this, cx| {
                    this.retry(cx)
                })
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
                    .when(!data.tracks.is_empty(), |this| {
                        this.child(self.render_footer(data, &theme, cx))
                    })
                    .child(render_page_container().children(data.sections.iter().cloned()))
                    .when_some(header_height.filter(|_| is_collapsed), |this, height| {
                        this.child(self.render_sticky_header(data, height, &theme, cx))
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
