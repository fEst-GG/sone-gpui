use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use super::card_row::EDGE_PADDING_PX;
use super::focus::{FocusRing, FocusTarget};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::format::format_time;
use crate::library::{format_artist_names, format_display_title};
use crate::menu::{MenuTarget, TrackTarget};

const ROW_HEIGHT_PX: f32 = 64.;

pub fn render_track_row(
    ring: &FocusRing,
    id: String,
    number: usize,
    track: &TidalTrack,
    is_current: bool,
    theme: &DerivedTheme,
) -> FocusTarget {
    let title_color = if is_current {
        theme.accent
    } else {
        theme.text_primary
    };
    let content = div()
        .h(px(ROW_HEIGHT_PX))
        .px_4()
        .flex()
        .items_center()
        .gap_6()
        .child(
            div()
                .w(px(40.))
                .flex_shrink_0()
                .text_right()
                .text_size(px(18.))
                .text_color(theme.text_muted)
                .child(number.to_string()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(20.))
                        .font_weight(TypeRole::BodyLarge.emphasized_weight())
                        .text_color(title_color)
                        .truncate()
                        .child(format_display_title(track)),
                )
                .child(
                    div()
                        .text_size(px(16.))
                        .text_color(theme.text_muted)
                        .truncate()
                        .child(format_artist_names(track)),
                ),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_size(px(16.))
                .text_color(theme.text_muted)
                .child(format_time(track.duration as f32)),
        );
    let menu = MenuTarget::Track(Box::new(TrackTarget {
        track: track.clone(),
        playlist: None,
    }));
    FocusTarget::new(ring, id, content)
        .group("tv-tracks")
        .menu(Some(menu))
}

pub fn render_track_column(rows: impl IntoIterator<Item = FocusTarget>) -> Div {
    div()
        .px(px(EDGE_PADDING_PX))
        .flex()
        .flex_col()
        .gap_1()
        .children(rows)
}
