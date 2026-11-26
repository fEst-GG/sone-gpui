use gpui_kit::*;

use crate::appearance::DerivedTheme;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RowStyle {
    Tile,
    List,
    Sidebar,
    Compact,
}

pub(super) struct Metrics {
    pub cover_size: f32,
    pub icon_size: f32,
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
                title_size: 13.,
                title_line_height: None,
                subtitle_size: 12.,
                subtitle_line_height: 18.,
            },
            Self::List => Metrics {
                cover_size: 40.,
                icon_size: 14.,
                title_size: 14.,
                title_line_height: Some(21.),
                subtitle_size: 12.,
                subtitle_line_height: 18.,
            },
            Self::Sidebar => Metrics {
                cover_size: 40.,
                icon_size: 14.,
                title_size: 14.,
                title_line_height: Some(19.25),
                subtitle_size: 12.,
                subtitle_line_height: 16.5,
            },
            Self::Compact => Metrics {
                cover_size: 24.,
                icon_size: 11.,
                title_size: 13.,
                title_line_height: Some(18.),
                subtitle_size: 12.,
                subtitle_line_height: 18.,
            },
        }
    }

    pub(super) fn hover_background(self, theme: &DerivedTheme) -> Rgba {
        match self {
            Self::Tile | Self::List => theme.bg_inset,
            Self::Sidebar | Self::Compact => theme.border_subtle,
        }
    }

    pub(super) fn subtitle_color(self, theme: &DerivedTheme) -> Rgba {
        match self {
            Self::Sidebar => theme.text_faint,
            _ => theme.text_muted,
        }
    }
}
