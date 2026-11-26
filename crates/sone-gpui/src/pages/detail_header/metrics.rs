use gpui_kit::App;

use crate::window_layout::{AdaptiveLayout, LayoutClass};

const REGULAR_COVER_SIZE: f32 = 232.;
const CONTROLS_HEIGHT: f32 = 42.5;

#[derive(Clone, Copy)]
pub struct HeaderMetrics {
    pub(super) summary_top: f32,
    pub(super) summary_bottom: f32,
    pub(super) controls_top: f32,
    pub(super) controls_bottom: f32,
    pub(super) label_line_height: Option<f32>,
    pub(super) title_line_height: f32,
    pub(super) title_offset: f32,
    pub(super) text_bottom: f32,
    pub(super) is_text_clipped: bool,
    pub(super) cover_size: f32,
    pub(super) title_size: f32,
    pub(super) row_bottom: f32,
    pub(super) is_compact: bool,
    pub(super) is_stacked: bool,
}

impl HeaderMetrics {
    pub const PLAYLIST: Self = Self {
        summary_top: 33.,
        summary_bottom: 33.,
        controls_top: 18.,
        controls_bottom: 25.,
        label_line_height: Some(18.),
        title_line_height: 52.5,
        title_offset: -1.,
        text_bottom: 4.,
        is_text_clipped: true,
        ..Self::STANDARD
    };
    pub const LOVED_TRACKS: Self = Self {
        summary_top: 32.,
        summary_bottom: 32.,
        controls_top: 20.,
        controls_bottom: 19.,
        label_line_height: Some(18.),
        title_line_height: 42.,
        title_offset: -1.,
        text_bottom: 2.,
        is_text_clipped: false,
        ..Self::STANDARD
    };
    pub const STANDARD: Self = Self {
        summary_top: 32.,
        summary_bottom: 32.,
        controls_top: 20.,
        controls_bottom: 20.,
        label_line_height: None,
        title_line_height: 52.5,
        title_offset: 0.,
        text_bottom: 4.,
        is_text_clipped: false,
        cover_size: REGULAR_COVER_SIZE,
        title_size: 42.,
        row_bottom: 16.,
        is_compact: false,
        is_stacked: false,
    };
    const COMPACT: Self = Self {
        summary_top: 16.,
        summary_bottom: 16.,
        controls_top: 8.,
        controls_bottom: 12.,
        label_line_height: Some(18.),
        title_line_height: 40.,
        title_offset: 0.,
        text_bottom: 2.,
        is_text_clipped: true,
        cover_size: 140.,
        title_size: 32.,
        row_bottom: 8.,
        is_compact: true,
        is_stacked: false,
    };
    const MOBILE: Self = Self {
        summary_top: 16.,
        summary_bottom: 12.,
        controls_top: 8.,
        controls_bottom: 14.,
        label_line_height: Some(18.),
        title_line_height: 34.,
        title_offset: 0.,
        text_bottom: 4.,
        is_text_clipped: false,
        cover_size: 128.,
        title_size: 26.,
        row_bottom: 10.,
        is_compact: false,
        is_stacked: true,
    };

    pub fn resolve(self, cx: &App) -> Self {
        if AdaptiveLayout::try_global(cx)
            .is_some_and(|layout| layout.read(cx).class().uses_mobile_shell())
        {
            return Self::MOBILE;
        }
        let is_compact = AdaptiveLayout::try_global(cx).is_some_and(|layout| {
            let layout = layout.read(cx);
            let is_desktop = matches!(
                layout.class(),
                LayoutClass::Wide | LayoutClass::Narrow | LayoutClass::Rail
            );
            is_desktop && layout.is_short()
        });
        match is_compact {
            true => Self::COMPACT,
            false => self,
        }
    }

    pub fn measure_height(self, regular_height: f32, footer_height: f32) -> f32 {
        match self.is_compact || self.is_stacked {
            true => {
                self.summary_top
                    + self.cover_size
                    + self.summary_bottom
                    + self.controls_top
                    + CONTROLS_HEIGHT
                    + self.controls_bottom
                    + footer_height
            }
            false => regular_height,
        }
    }

    pub fn row_bottom(self) -> f32 {
        self.row_bottom
    }

    pub fn is_stacked(self) -> bool {
        self.is_stacked
    }

    pub fn scale_to_cover(self, regular_size: f32) -> f32 {
        regular_size * self.cover_size / REGULAR_COVER_SIZE
    }
}
