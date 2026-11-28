use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::{TidalArtist, TidalTrack};

use crate::appearance::{DerivedTheme, TypeRole};
use crate::collection::{HeartButton, HeartTarget};
use crate::icon_button::{IconButton, IconTone};
use crate::library::track_rows::TrackColumns;
use crate::menu::{new_more_button, MenuHost, MenuTarget, TrackTarget};
use crate::motion::render_bounce_bars;
use crate::playback::is_video;
use crate::window_layout::AdaptiveLayout;

pub(crate) const PAGE_MAX_WIDTH: f32 = 1520.;
pub(crate) const HEADER_HEIGHT: f32 = 381.;
pub(crate) const COLUMN_HEADER_HEIGHT: f32 = 51.;
pub(crate) const ROW_HEIGHT: f32 = 60.;
pub(crate) const NUMBER_WIDTH: f32 = 36.;
pub(crate) const TITLE_MIN_WIDTH: f32 = 140.;
pub(crate) const ARTIST_MIN_WIDTH: f32 = 90.;
pub(crate) const DATE_MIN_WIDTH: f32 = 80.;
pub(crate) const DURATION_WIDTH: f32 = 72.;
pub(crate) const ACTIONS_WIDTH: f32 = 100.;
pub(crate) const GRID_GAP: f32 = 16.;
pub(crate) const GRID_PADDING: f32 = 32.;
pub(crate) const UNKNOWN_ARTIST: &str = "Unknown Artist";

#[derive(Clone, Copy)]
pub(crate) enum Column {
    Number,
    Title,
    Artist,
    Album,
    DateAdded,
    Duration,
    Actions,
}

pub(crate) fn render_cell(kind: Column) -> Div {
    let cell = div().flex().items_center().min_w_0();
    match kind {
        Column::Number => cell.w(px(NUMBER_WIDTH)).flex_shrink_0().justify_end(),
        Column::Title => cell
            .flex_grow(4.)
            .flex_basis(px(0.))
            .min_w(px(TITLE_MIN_WIDTH)),
        Column::Artist | Column::Album => cell
            .flex_grow(2.)
            .flex_basis(px(0.))
            .min_w(px(ARTIST_MIN_WIDTH)),
        Column::DateAdded => cell
            .flex_grow(1.)
            .flex_basis(px(0.))
            .min_w(px(DATE_MIN_WIDTH)),
        Column::Duration => cell.w(px(DURATION_WIDTH)).flex_shrink_0().justify_end(),
        Column::Actions => cell.w(px(ACTIONS_WIDTH)).flex_shrink_0().justify_end(),
    }
}

pub(crate) fn render_track_grid() -> Div {
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(GRID_GAP))
        .px(px(GRID_PADDING / 2.))
}

pub(crate) fn render_page_column() -> Div {
    div().mx_auto().w_full().max_w(px(PAGE_MAX_WIDTH))
}

pub(crate) fn render_track_number(
    index: usize,
    is_active: bool,
    is_playing_here: bool,
    hover_group: Option<SharedString>,
    theme: &DerivedTheme,
) -> AnyElement {
    if is_playing_here {
        return render_bounce_bars(3., 16., 3., theme).into_any_element();
    }
    let number_color = if is_active {
        theme.accent
    } else {
        theme.text_muted
    };
    div()
        .child(
            div()
                .text_size(px(15.))
                .font_weight(TypeRole::BodyMedium.weight())
                .text_color(number_color)
                .when_some(hover_group.clone(), |this, group| {
                    this.group_hover(group, |style| style.invisible())
                })
                .child((index + 1).to_string()),
        )
        .children(hover_group.map(|group| {
            div()
                .absolute()
                .invisible()
                .group_hover(group, |style| style.visible())
                .child(
                    svg()
                        .path("icons/play-filled.svg")
                        .size(px(14.))
                        .text_color(theme.text_primary),
                )
        }))
        .relative()
        .flex()
        .items_center()
        .justify_end()
        .into_any_element()
}

pub(crate) fn render_explicit_badge(theme: &DerivedTheme) -> impl IntoElement {
    div()
        .flex_shrink_0()
        .size(px(15.))
        .rounded(px(3.))
        .flex()
        .items_center()
        .justify_center()
        .bg(theme.text_faint.alpha(0.15))
        .text_color(theme.text_muted)
        .text_size(px(9.))
        .line_height(px(9.))
        .font_weight(TypeRole::LabelSmall.emphasized_weight())
        .child("E")
}

pub(crate) fn render_ai_badge(theme: &DerivedTheme) -> impl IntoElement {
    render_tinted_ai_badge(theme.text_faint.alpha(0.15), theme.text_muted)
}

pub(crate) fn render_tinted_ai_badge(background: Rgba, color: Rgba) -> Div {
    div()
        .flex_shrink_0()
        .h(px(15.))
        .px_1()
        .rounded(px(3.))
        .flex()
        .items_center()
        .justify_center()
        .bg(background)
        .text_color(color)
        .text_size(px(9.))
        .line_height(px(9.))
        .font_weight(TypeRole::LabelSmall.emphasized_weight())
        .child("AI")
}

pub(crate) fn render_skeleton_row(
    has_date_column: bool,
    theme: &DerivedTheme,
    cx: &App,
) -> AnyElement {
    let render_bar = |width: DefiniteLength, height: f32, color: Rgba| {
        div().w(width).h(px(height)).rounded(px(4.)).bg(color)
    };
    let faint_color = theme.bg_surface_hover.alpha(0.6);
    if AdaptiveLayout::uses_mobile_shell(cx) {
        return div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(12.))
            .py(px(8.))
            .child(
                div()
                    .size(px(44.))
                    .flex_shrink_0()
                    .rounded(px(4.))
                    .bg(theme.bg_surface_hover),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(render_bar(relative(0.6), 16., theme.bg_surface_hover))
                    .child(render_bar(relative(0.4), 12., faint_color)),
            )
            .into_any_element();
    }
    let columns = TrackColumns {
        has_date_added: has_date_column,
        ..TrackColumns::PLAYLIST
    }
    .fit_to_layout(cx);
    render_track_grid()
        .h(px(ROW_HEIGHT))
        .child(render_cell(Column::Number).child(render_bar(
            px(20.).into(),
            16.,
            theme.bg_surface_hover,
        )))
        .child(
            render_cell(Column::Title)
                .gap_3()
                .child(
                    div()
                        .size(px(40.))
                        .flex_shrink_0()
                        .rounded(px(4.))
                        .bg(theme.bg_surface_hover),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(render_bar(relative(0.6), 16., theme.bg_surface_hover))
                        .child(render_bar(relative(0.4), 12., faint_color)),
                ),
        )
        .when(columns.has_artist, |this| {
            this.child(
                render_cell(Column::Artist)
                    .debug_selector(|| "skeleton-artist".to_string())
                    .child(render_bar(relative(0.6), 14., faint_color)),
            )
        })
        .when(columns.has_album, |this| {
            this.child(render_cell(Column::Album).child(render_bar(
                relative(0.6),
                14.,
                faint_color,
            )))
        })
        .when(columns.has_date_added, |this| {
            this.child(render_cell(Column::DateAdded).child(render_bar(
                relative(0.4),
                14.,
                faint_color,
            )))
        })
        .when(columns.has_duration, |this| {
            this.child(render_cell(Column::Duration).child(render_bar(
                px(32.).into(),
                14.,
                faint_color,
            )))
        })
        .child(render_cell(Column::Actions))
        .into_any_element()
}

pub fn format_display_title(track: &TidalTrack) -> String {
    match track
        .version
        .as_deref()
        .filter(|version| !version.is_empty())
    {
        Some(version) => format!("{} ({version})", track.title),
        None => track.title.clone(),
    }
}

pub(super) type AddHandler = Rc<dyn Fn(&mut App)>;

pub(super) fn render_add_to_current(
    index: usize,
    on_add: AddHandler,
    theme: &DerivedTheme,
) -> IconButton {
    IconButton::new(("track-add-current", index), "icons/list-plus.svg")
        .tone(IconTone::Muted)
        .icon_size(18.)
        .size(30.)
        .hover_color(theme.accent)
        .tooltip("Add to this playlist")
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            on_add(cx);
        })
}

pub(super) fn render_track_actions(
    group: SharedString,
    index: usize,
    target: TrackTarget,
    on_add: Option<AddHandler>,
    has_menu: bool,
    theme: &DerivedTheme,
) -> Div {
    let heart = HeartButton::for_row(
        ("track-heart", index),
        HeartTarget::for_track(&target.track),
    );
    let track_id = target.track.id;
    let more_button = new_more_button(("track-more", index), MenuTarget::Track(Box::new(target)))
        .tone(IconTone::Muted)
        .icon_size(18.)
        .size(30.)
        .reveal_on_hover(group);
    let add_button = match on_add {
        Some(on_add) => render_add_to_current(index, on_add, theme),
        None => IconButton::new(("track-add", index), "icons/plus.svg")
            .tone(IconTone::Muted)
            .icon_size(18.)
            .size(30.)
            .tooltip("Add to playlist")
            .on_anchor_click(move |bounds, window, cx| {
                MenuHost::open_playlist_picker(vec![track_id], bounds, window, cx);
            }),
    };
    div()
        .flex()
        .items_center()
        .justify_end()
        .gap_2()
        .when(has_menu, |this| this.child(more_button))
        .child(add_button)
        .child(heart)
}

pub fn track_cover_id(track: &TidalTrack) -> Option<&str> {
    if is_video(track) {
        return track.image_id.as_deref();
    }
    track
        .album
        .as_ref()
        .and_then(|album| album.cover.as_deref())
}

pub fn list_track_artists(track: &TidalTrack) -> Vec<&TidalArtist> {
    match &track.artists {
        Some(artists) if !artists.is_empty() => artists.iter().collect(),
        _ => track.artist.iter().collect(),
    }
}

pub fn format_artist_names(track: &TidalTrack) -> String {
    let artists = list_track_artists(track);
    if artists.is_empty() {
        return UNKNOWN_ARTIST.to_string();
    }
    artists
        .iter()
        .map(|artist| artist.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::{format_artist_names, format_display_title};
    use tidal_client::tidal_api::TidalTrack;

    fn make_track(value: serde_json::Value) -> TidalTrack {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn versions_are_appended_to_the_title() {
        let track = make_track(serde_json::json!({
            "id": 1, "title": "Song", "duration": 200, "version": "Live"
        }));
        assert_eq!(format_display_title(&track), "Song (Live)");
        let plain = make_track(serde_json::json!({ "id": 1, "title": "Song", "duration": 200 }));
        assert_eq!(format_display_title(&plain), "Song");
    }

    #[test]
    fn all_artists_are_listed_before_falling_back_to_the_main_one() {
        let track = make_track(serde_json::json!({
            "id": 1, "title": "Song", "duration": 200,
            "artist": { "id": 1, "name": "Main" },
            "artists": [{ "id": 1, "name": "Main" }, { "id": 2, "name": "Guest" }]
        }));
        assert_eq!(format_artist_names(&track), "Main, Guest");
        let single = make_track(serde_json::json!({
            "id": 1, "title": "Song", "duration": 200,
            "artist": { "id": 1, "name": "Main" }
        }));
        assert_eq!(format_artist_names(&single), "Main");
        let unknown_artist =
            make_track(serde_json::json!({ "id": 1, "title": "Song", "duration": 200 }));
        assert_eq!(format_artist_names(&unknown_artist), "Unknown Artist");
    }
}
