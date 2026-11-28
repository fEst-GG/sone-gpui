mod desktop;
mod mobile;
#[cfg(test)]
mod tests;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use super::track_list::{
    render_cell, render_track_grid, track_cover_id, AddHandler, Column, ACTIONS_WIDTH,
    ARTIST_MIN_WIDTH, DATE_MIN_WIDTH, DURATION_WIDTH, GRID_GAP, GRID_PADDING, NUMBER_WIDTH,
    PAGE_MAX_WIDTH, TITLE_MIN_WIDTH,
};
use crate::appearance::{render_tracked_line, DerivedTheme, TypeRole, SCROLLBAR_WIDTH};
use crate::menu::TrackTarget;
use crate::navigation::ViewSelected;
use crate::offline::Downloads;
use crate::pages::links::ArtistRef;
use crate::pages::measure::ContentWidth;
use crate::pages::page::page_side_padding;
use crate::playback::{is_video, ContentPrefs, Player};
use crate::window_layout::AdaptiveLayout;

const UNPLAYABLE_OPACITY: f32 = 0.4;

#[derive(Clone, Copy)]
pub struct TrackColumns {
    pub has_cover: bool,
    pub has_artist: bool,
    pub has_album: bool,
    pub has_date_added: bool,
    pub has_duration: bool,
    pub is_album_numbered: bool,
    pub row_height: Option<f32>,
}

impl TrackColumns {
    pub const PLAYLIST: Self = Self {
        has_cover: true,
        has_artist: true,
        has_album: true,
        has_date_added: false,
        has_duration: true,
        is_album_numbered: false,
        row_height: Some(60.),
    };
    pub const FAVORITES: Self = Self {
        has_cover: true,
        has_artist: true,
        has_album: true,
        has_date_added: true,
        has_duration: true,
        is_album_numbered: false,
        row_height: Some(60.),
    };
    pub const ALBUM: Self = Self {
        has_cover: false,
        has_artist: true,
        has_album: false,
        has_date_added: false,
        has_duration: true,
        is_album_numbered: true,
        row_height: None,
    };
}

impl TrackColumns {
    pub fn fit_to_layout(self, cx: &App) -> Self {
        let Some(content_width) = ContentWidth::get(cx) else {
            return self;
        };
        let available_width = (content_width - SCROLLBAR_WIDTH).min(PAGE_MAX_WIDTH)
            - 2. * f32::from(page_side_padding(cx))
            - GRID_PADDING;
        let mut columns = self;
        for drop_next in [
            |columns: &mut Self| columns.has_album = false,
            |columns: &mut Self| columns.has_date_added = false,
            |columns: &mut Self| columns.has_artist = false,
            |columns: &mut Self| columns.has_duration = false,
        ] {
            if columns.min_width() <= available_width {
                break;
            }
            drop_next(&mut columns);
        }
        columns
    }

    fn min_width(self) -> f32 {
        let optional_widths = [
            (self.has_artist, ARTIST_MIN_WIDTH),
            (self.has_album, ARTIST_MIN_WIDTH),
            (self.has_date_added, DATE_MIN_WIDTH),
            (self.has_duration, DURATION_WIDTH),
        ];
        let cell_widths = optional_widths
            .into_iter()
            .filter(|(is_shown, _)| *is_shown)
            .map(|(_, width)| width)
            .chain([NUMBER_WIDTH, TITLE_MIN_WIDTH, ACTIONS_WIDTH]);
        let (count, width) =
            cell_widths.fold((0, 0.), |(count, sum), width| (count + 1, sum + width));
        width + GRID_GAP * (count - 1) as f32
    }
}

pub struct RowPlayback {
    pub player: Entity<Player>,
    pub is_active: bool,
    pub is_playing_here: bool,
}

pub fn collect_track_artist_refs(track: &TidalTrack) -> Vec<ArtistRef> {
    super::track_list::list_track_artists(track)
        .into_iter()
        .map(|artist| ArtistRef {
            id: artist.id,
            name: artist.name.clone(),
        })
        .collect()
}

pub fn render_track_header(columns: TrackColumns, theme: &DerivedTheme, cx: &App) -> Div {
    if AdaptiveLayout::uses_mobile_shell(cx) {
        return div();
    }
    let columns = columns.fit_to_layout(cx);
    let render_label = |text: &'static str| {
        div()
            .whitespace_nowrap()
            .child(render_tracked_line(text, 12., 0.1))
    };
    render_track_grid()
        .debug_selector(|| "track-header".to_string())
        .py_3()
        .mb_2()
        .border_b_1()
        .border_color(theme.bg_inset)
        .text_size(px(12.))
        .line_height(px(18.))
        .font_weight(TypeRole::LabelMedium.weight())
        .text_color(theme.text_muted)
        .child(render_cell(Column::Number).child(render_label("#")))
        .child(render_cell(Column::Title).child(render_label("TITLE")))
        .when(columns.has_artist, |this| {
            this.child(render_cell(Column::Artist).child(render_label("ARTIST")))
        })
        .when(columns.has_album, |this| {
            this.child(render_cell(Column::Album).child(render_label("ALBUM")))
        })
        .when(columns.has_date_added, |this| {
            this.child(render_cell(Column::DateAdded).child(render_label("DATE ADDED")))
        })
        .when(columns.has_duration, |this| {
            this.child(render_cell(Column::Duration).child(render_label("TIME")))
        })
        .child(render_cell(Column::Actions))
}

pub struct RowContent {
    pub index: usize,
    pub number: Option<usize>,
    pub target: TrackTarget,
    pub on_add: Option<AddHandler>,
}

impl RowContent {
    pub fn new(index: usize, track: &TidalTrack) -> Self {
        Self {
            index,
            number: None,
            target: TrackTarget {
                track: track.clone(),
                playlist: None,
            },
            on_add: None,
        }
    }
}

pub(super) struct RowProps {
    pub(super) index: usize,
    pub(super) number_override: Option<usize>,
    pub(super) columns: TrackColumns,
    pub(super) playback: RowPlayback,
    pub(super) theme: DerivedTheme,
    pub(super) target: TrackTarget,
    pub(super) on_add: Option<AddHandler>,
    pub(super) is_blocked: bool,
    pub(super) is_playable: bool,
    pub(super) is_video: bool,
    pub(super) artists: Vec<ArtistRef>,
    pub(super) cover_id: Option<String>,
}

impl RowProps {
    fn new(
        content: RowContent,
        columns: TrackColumns,
        playback: RowPlayback,
        theme: &DerivedTheme,
        cx: &App,
    ) -> Self {
        let RowContent {
            index,
            number,
            target,
            on_add,
        } = content;
        let is_blocked = ContentPrefs::current(cx).blocks(&target.track);
        let is_playable = !is_blocked
            && Downloads::global(cx)
                .read(cx)
                .is_playable(target.track.id, cx);
        let artists = collect_track_artist_refs(&target.track);
        let is_video = is_video(&target.track);
        let cover_id = track_cover_id(&target.track).map(str::to_owned);
        Self {
            index,
            number_override: number,
            columns,
            playback,
            theme: *theme,
            target,
            on_add,
            is_blocked,
            is_playable,
            is_video,
            artists,
            cover_id,
        }
    }
}

pub(super) fn render_video_badge(theme: &DerivedTheme) -> impl IntoElement {
    div()
        .flex_shrink_0()
        .h(px(15.))
        .px_1()
        .rounded(px(3.))
        .flex()
        .items_center()
        .justify_center()
        .bg(theme.text_faint.alpha(0.15))
        .text_color(theme.text_muted)
        .text_size(px(9.))
        .line_height(px(9.))
        .font_weight(TypeRole::LabelSmall.emphasized_weight())
        .child("VIDEO")
}

pub fn render_track_row<V: EventEmitter<ViewSelected> + 'static>(
    content: RowContent,
    columns: TrackColumns,
    playback: RowPlayback,
    theme: &DerivedTheme,
    cx: &mut Context<V>,
    on_play: impl Fn(&mut V, usize, &mut Window, &mut Context<V>) + 'static,
) -> Stateful<Div> {
    let props = RowProps::new(content, columns.fit_to_layout(cx), playback, theme, cx);
    match AdaptiveLayout::uses_mobile_shell(cx) {
        true => mobile::render_mobile_row(props, cx, on_play),
        false => desktop::render_desktop_row(props, cx, on_play),
    }
}
