use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use super::PlaylistView;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::library::track_list::{list_track_artists, UNKNOWN_ARTIST};
use crate::navigation::{AppView, ViewSelected};

impl PlaylistView {
    pub(super) fn render_artist_links(
        &self,
        track: &TidalTrack,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let artists = list_track_artists(track);
        let links = div()
            .flex()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_size(px(14.))
            .font_weight(TypeRole::BodyMedium.weight())
            .text_color(theme.text_muted);
        if artists.is_empty() {
            return links.child(UNKNOWN_ARTIST);
        }
        let hover_text = theme.text_primary;
        links.children(artists.into_iter().enumerate().map(|(position, artist)| {
            let view = AppView::Artist {
                artist_id: artist.id,
                name: artist.name.clone(),
            };
            div()
                .flex()
                .flex_shrink_0()
                .when(position > 0, |this| this.child(", "))
                .child(
                    div()
                        .id(("artist-link", position))
                        .debug_selector(|| format!("artist-link-{}-{position}", artist.id))
                        .cursor_pointer()
                        .hover(move |style| style.text_color(hover_text).underline())
                        .child(artist.name.clone())
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.stop_propagation();
                            cx.emit(ViewSelected(view.clone()));
                        })),
                )
        }))
    }

    pub(super) fn render_album_link(
        &self,
        track: &TidalTrack,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let hover_text = theme.text_primary;
        let album = track.album.as_ref();
        let view = album.map(|album| AppView::Album {
            album_id: album.id,
            title: album.title.clone(),
        });
        div()
            .id("album-link")
            .min_w_0()
            .text_size(px(14.))
            .font_weight(TypeRole::BodyMedium.weight())
            .text_color(theme.text_muted)
            .truncate()
            .child(album.map(|album| album.title.clone()).unwrap_or_default())
            .when_some(view, |this, view| {
                this.cursor_pointer()
                    .hover(move |style| style.text_color(hover_text).underline())
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.stop_propagation();
                        cx.emit(ViewSelected(view.clone()));
                    }))
            })
    }
}
