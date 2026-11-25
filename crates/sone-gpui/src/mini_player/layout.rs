const NARROW_PADDING: f32 = 6.;
const COMPACT_PADDING_X: f32 = 8.;
const COMPACT_PADDING_TOP: f32 = 8.;
const COMPACT_PADDING_BOTTOM: f32 = 12.;
const COMPACT_ROW_GAP: f32 = 6.;
const COMPACT_CONTROLS_HEIGHT: f32 = 32.;
const FULL_PADDING: f32 = 8.;
const FULL_PROGRESS_HEIGHT: f32 = 8. + 16.5;
const FULL_INFO_GAP: f32 = 6.;
const FULL_TITLE_HEIGHT: f32 = 22.5;
const FULL_ARTIST_HEIGHT: f32 = 2. + 21.;
const FULL_SOURCE_HEIGHT: f32 = 2. + 18.;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metrics {
    pub width: f32,
    pub height: f32,
    pub content_width: f32,
    pub content_height: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NarrowControls {
    pub has_next: bool,
    pub has_previous: bool,
    pub has_volume: bool,
    pub has_repeat: bool,
    pub has_shuffle: bool,
    pub has_share: bool,
}

impl NarrowControls {
    pub fn for_width(width: f32) -> Self {
        Self {
            has_next: width >= 260.,
            has_previous: width >= 300.,
            has_volume: width >= 370.,
            has_repeat: width >= 420.,
            has_shuffle: width >= 470.,
            has_share: width >= 520.,
        }
    }
}

pub fn fit_narrow_art(width: f32, height: f32) -> f32 {
    (height - 2. * NARROW_PADDING)
        .min(0.3 * (width - 2. * NARROW_PADDING))
        .max(0.)
}

pub fn fit_compact_art(width: f32, height: f32) -> f32 {
    let row_height = height
        - COMPACT_PADDING_TOP
        - COMPACT_PADDING_BOTTOM
        - COMPACT_ROW_GAP
        - COMPACT_CONTROLS_HEIGHT;
    row_height
        .min(0.4 * (width - 2. * COMPACT_PADDING_X))
        .max(0.)
}

pub fn has_compact_source(height: f32, has_source: bool) -> bool {
    height >= 130. && has_source
}

pub fn has_compact_extras(width: f32) -> bool {
    width >= 300.
}

pub fn is_compact_volume_horizontal(height: f32) -> bool {
    height < 180.
}

pub fn fit_full_art(width: f32, height: f32, has_source: bool) -> f32 {
    let info =
        FULL_TITLE_HEIGHT + FULL_ARTIST_HEIGHT + if has_source { FULL_SOURCE_HEIGHT } else { 0. };
    let area_height = height - 2. * FULL_PADDING - FULL_PROGRESS_HEIGHT - FULL_INFO_GAP - info;
    area_height.min(width - 2. * FULL_PADDING).max(0.)
}

#[cfg(test)]
mod tests {
    use super::{
        fit_compact_art, fit_full_art, fit_narrow_art, has_compact_extras, has_compact_source,
        is_compact_volume_horizontal, NarrowControls,
    };

    #[test]
    fn narrow_controls_appear_one_by_one_as_the_width_grows() {
        let counts: Vec<_> = [250., 260., 300., 370., 420., 470., 520.]
            .map(|width| {
                let controls = NarrowControls::for_width(width);
                [
                    controls.has_next,
                    controls.has_previous,
                    controls.has_volume,
                    controls.has_repeat,
                    controls.has_shuffle,
                    controls.has_share,
                ]
                .iter()
                .filter(|is_shown| **is_shown)
                .count()
            })
            .to_vec();
        assert_eq!(counts, [0, 1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn the_narrow_cover_is_the_height_or_30_percent_of_the_width() {
        assert_eq!(fit_narrow_art(300., 60.), 48.);
        assert!((fit_narrow_art(100., 60.) - 26.4).abs() < 0.001);
    }

    #[test]
    fn the_compact_cover_is_what_the_controls_row_leaves_or_40_percent_of_the_width() {
        assert_eq!(fit_compact_art(400., 172.), 114.);
        assert_eq!(fit_compact_art(200., 172.), 73.6);
    }

    #[test]
    fn the_compact_extras_follow_the_width_and_the_height() {
        assert!(!has_compact_extras(299.));
        assert!(has_compact_extras(300.));
        assert!(!has_compact_source(129., true));
        assert!(has_compact_source(130., true));
        assert!(!has_compact_source(200., false));
        assert!(is_compact_volume_horizontal(179.));
        assert!(!is_compact_volume_horizontal(180.));
    }

    #[test]
    fn the_full_cover_is_square_in_what_the_text_and_the_progress_bar_leave() {
        assert_eq!(
            fit_full_art(348., 172., false),
            172. - 16. - 24.5 - 6. - 45.5
        );
        assert!(fit_full_art(348., 172., true) < fit_full_art(348., 172., false));
        assert_eq!(fit_full_art(100., 700., false), 84.);
    }
}
