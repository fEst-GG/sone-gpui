use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use super::colors::VibrantColors;
use super::commands::{is_navigable, show_album, show_artist, show_source};
use super::view::MiniView;
use crate::appearance::TypeRole;
use crate::library::format_display_title;
use crate::library::track_list::render_tinted_ai_badge;
use crate::playback::PlaybackSource;

pub(super) struct TextSizes {
    pub title: f32,
    pub artist: f32,
    pub source: Option<f32>,
}

fn render_ai_badge(colors: &VibrantColors) -> impl IntoElement {
    let background = if colors.is_dark {
        rgba(0xffffff26)
    } else {
        rgba(0x0000001a)
    };
    render_tinted_ai_badge(background, colors.text_secondary)
        .debug_selector(|| "mini-ai".to_string())
}

fn render_line(
    id: &'static str,
    text: impl Into<SharedString>,
    size: f32,
    line_height: f32,
    color: Rgba,
    is_bold: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(|| id.to_string())
        .max_w_full()
        .min_w_0()
        .truncate()
        .text_size(px(size))
        .line_height(px(line_height))
        .text_color(color)
        .when(is_bold, |this| {
            this.font_weight(TypeRole::TitleMedium.emphasized_weight())
        })
        .child(text.into())
}

fn style_as_link(line: Stateful<Div>) -> Stateful<Div> {
    line.cursor_pointer()
        .hover(|style| style.text_color(rgb(0xffffff)).underline())
}

impl MiniView {
    pub(super) fn render_text_block(
        &self,
        track: &TidalTrack,
        source: Option<&PlaybackSource>,
        sizes: &TextSizes,
        colors: &VibrantColors,
    ) -> Div {
        let (album, artist) = (track.clone(), track.clone());
        let artist_name = track
            .artist
            .as_ref()
            .map(|artist| artist.name.clone())
            .unwrap_or_default();
        let source_line = sizes.source.zip(source).map(|(size, source)| {
            let line = render_line(
                "mini-source",
                format!("Playing from {}", source.name),
                size,
                size * 1.5,
                colors.text_muted,
                false,
            )
            .mt(px(2.));
            match is_navigable(source) {
                true => {
                    let (source, track_id) = (source.clone(), track.id);
                    style_as_link(line).on_click(move |_, _, cx| show_source(&source, track_id, cx))
                }
                false => line,
            }
        });
        div()
            .flex()
            .flex_col()
            .items_start()
            .justify_center()
            .min_w_0()
            .flex_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .min_w_0()
                    .max_w_full()
                    .child(
                        style_as_link(render_line(
                            "mini-title",
                            format_display_title(track),
                            sizes.title,
                            sizes.title * 1.25,
                            colors.text_primary,
                            true,
                        ))
                        .on_click(move |_, _, cx| show_album(&album, cx)),
                    )
                    .when(track.ai == Some(true), |this| {
                        this.child(render_ai_badge(colors))
                    }),
            )
            .child(
                style_as_link(render_line(
                    "mini-artist",
                    artist_name,
                    sizes.artist,
                    sizes.artist * 1.5,
                    colors.text_secondary,
                    false,
                ))
                .mt(px(2.))
                .on_click(move |_, _, cx| show_artist(&artist, cx)),
            )
            .children(source_line)
    }
}
