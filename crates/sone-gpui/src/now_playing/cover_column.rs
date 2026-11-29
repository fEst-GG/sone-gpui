use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use super::view::DrawerView;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::library::{
    format_artist_names, format_display_title, render_ai_badge, render_explicit_badge,
    track_cover_id,
};

const COVER_COLUMN_WIDTH: f32 = 0.45;
const COLUMN_PADDING: f32 = 40.;
const COVER_TEXT_GAP: f32 = 24.;
const MAX_COVER_SIZE: f32 = 640.;
const TEXT_BLOCK_HEIGHT: f32 = 59.5;
const TEXT_BLOCK_MAX_WIDTH: f32 = 520.;

pub(super) fn fit_cover_size(width: f32, height: f32) -> f32 {
    (width - 2. * COLUMN_PADDING)
        .min(height - 2. * COLUMN_PADDING - COVER_TEXT_GAP - TEXT_BLOCK_HEIGHT)
        .min(MAX_COVER_SIZE)
        .floor()
        .max(0.)
}

pub(crate) fn parse_vibrant_color(color: &str) -> Option<Rgba> {
    let digits = color.trim_start_matches('#');
    if digits.len() != 6 {
        return None;
    }
    let value = u32::from_str_radix(digits, 16).ok()?;
    Some(rgb(value))
}

impl DrawerView {
    pub(super) fn render_cover_column(
        &self,
        track: &TidalTrack,
        tab_column_width: f32,
        theme: &DerivedTheme,
    ) -> impl IntoElement {
        let cover_size = self
            .column
            .get()
            .map(|size| fit_cover_size(size.width.into(), size.height.into()));
        let cover_url = track_cover_id(track).and_then(|id| to_tidal_image_url(id, 640));
        div()
            .relative()
            .w(relative(1. - tab_column_width))
            .opacity(((1. - tab_column_width) / COVER_COLUMN_WIDTH).min(1.))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(COVER_TEXT_GAP))
            .p(px(COLUMN_PADDING))
            .child(self.column.probe())
            .when_some(cover_size, |this, size| {
                this.child(
                    div()
                        .debug_selector(|| "drawer-cover".to_string())
                        .size(px(size))
                        .flex_shrink_0()
                        .rounded_lg()
                        .overflow_hidden()
                        .bg(theme.bg_surface_hover)
                        .child(TidalImage::new(cover_url, ImageKind::Album).rounded(px(8.))),
                )
            })
            .child(render_track_heading(track, theme))
    }
}

fn render_track_heading(track: &TidalTrack, theme: &DerivedTheme) -> impl IntoElement {
    div()
        .flex_shrink_0()
        .w_full()
        .max_w(px(TEXT_BLOCK_MAX_WIDTH))
        .text_center()
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .gap_2()
                .min_w_0()
                .child(
                    div()
                        .debug_selector(|| "drawer-title".to_string())
                        .min_w_0()
                        .text_size(px(22.))
                        .line_height(px(33.))
                        .font_weight(TypeRole::TitleMedium.emphasized_weight())
                        .text_color(theme.text_primary)
                        .truncate()
                        .child(format_display_title(track)),
                )
                .when(track.explicit == Some(true), |this| {
                    this.child(render_explicit_badge(theme))
                })
                .when(track.ai == Some(true), |this| {
                    this.child(render_ai_badge(theme))
                }),
        )
        .child(
            div()
                .debug_selector(|| "drawer-artist".to_string())
                .mt_1()
                .text_size(px(15.))
                .line_height(px(22.5))
                .font_weight(TypeRole::BodyMedium.weight())
                .text_color(theme.text_muted)
                .truncate()
                .child(format_artist_names(track)),
        )
}

#[cfg(test)]
mod tests {
    use super::{fit_cover_size, parse_vibrant_color};

    #[test]
    fn the_cover_is_the_largest_square_that_fits_the_column_and_the_text() {
        assert_eq!(fit_cover_size(2000., 2000.), 640.);
        assert_eq!(fit_cover_size(500., 2000.), 420.);
        assert_eq!(fit_cover_size(2000., 700.), 536.);
        assert_eq!(fit_cover_size(60., 60.), 0.);
    }

    #[test]
    fn a_vibrant_color_is_a_six_digit_hex_with_or_without_the_hash() {
        assert!(parse_vibrant_color("#ff8800").is_some());
        assert!(parse_vibrant_color("ff8800").is_some());
        assert!(parse_vibrant_color("#f80").is_none());
        assert!(parse_vibrant_color("zzzzzz").is_none());
    }
}
