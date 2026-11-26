use gpui_kit::*;

use crate::appearance::DerivedTheme;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RowStyle {
    Tile,
    List,
    Sidebar,
    Compact,
    Feed,
    SearchHit,
    TopHit,
    Mobile,
}

pub(super) struct Metrics {
    pub cover_size: f32,
    pub icon_size: f32,
    pub scrim: u32,
    pub title_size: f32,
    pub title_line_height: Option<f32>,
    pub subtitle_size: f32,
    pub subtitle_line_height: f32,
}

impl RowStyle {
    pub(super) fn metrics(self) -> Metrics {
        match self {
            Self::Tile => Metrics {
                cover_size: 56.,
                icon_size: 18.,
                scrim: 0x00000066,
                title_size: 13.,
                title_line_height: None,
                subtitle_size: 12.,
                subtitle_line_height: 18.,
            },
            Self::List => Metrics {
                cover_size: 40.,
                icon_size: 14.,
                scrim: 0x00000066,
                title_size: 14.,
                title_line_height: Some(21.),
                subtitle_size: 12.,
                subtitle_line_height: 18.,
            },
            Self::Sidebar => Metrics {
                cover_size: 40.,
                icon_size: 14.,
                scrim: 0x00000066,
                title_size: 14.,
                title_line_height: Some(19.25),
                subtitle_size: 12.,
                subtitle_line_height: 16.5,
            },
            Self::Feed => Metrics {
                cover_size: 56.,
                icon_size: 20.,
                scrim: 0x0000004d,
                title_size: 14.,
                title_line_height: Some(20.),
                subtitle_size: 14.,
                subtitle_line_height: 20.,
            },
            Self::SearchHit => Metrics {
                cover_size: 48.,
                icon_size: 16.,
                scrim: 0x00000066,
                title_size: 14.,
                title_line_height: Some(21.),
                subtitle_size: 11.,
                subtitle_line_height: 16.,
            },
            Self::TopHit => Metrics {
                cover_size: 48.,
                icon_size: 16.,
                scrim: 0x00000066,
                title_size: 14.,
                title_line_height: Some(20.),
                subtitle_size: 12.,
                subtitle_line_height: 16.,
            },
            Self::Compact => Metrics {
                cover_size: 24.,
                icon_size: 11.,
                scrim: 0x00000066,
                title_size: 13.,
                title_line_height: Some(18.),
                subtitle_size: 12.,
                subtitle_line_height: 18.,
            },
            Self::Mobile => Metrics {
                cover_size: 44.,
                icon_size: 14.,
                scrim: 0x00000066,
                title_size: 14.,
                title_line_height: Some(20.5),
                subtitle_size: 13.,
                subtitle_line_height: 17.5,
            },
        }
    }

    pub(super) fn hover_background(self, theme: &DerivedTheme) -> Rgba {
        match self {
            Self::Tile | Self::List => theme.bg_inset,
            Self::Sidebar | Self::Compact | Self::SearchHit | Self::TopHit => theme.border_subtle,
            Self::Feed => theme.bg_surface_hover,
            Self::Mobile => theme.hl_faint,
        }
    }

    pub(super) fn active_background(self, theme: &DerivedTheme) -> Rgba {
        match self {
            Self::SearchHit => theme.border_subtle,
            Self::Mobile => theme.hl_faint,
            _ => theme.hl_med,
        }
    }

    pub(super) fn subtitle_color(self, theme: &DerivedTheme) -> Rgba {
        match self {
            Self::Sidebar | Self::SearchHit | Self::TopHit => theme.text_faint,
            Self::Feed => theme.text_secondary,
            _ => theme.text_muted,
        }
    }
}
