use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::{TidalArtist, TidalTrack};

use crate::appearance::{DerivedTheme, TypeRole};
use crate::collection::{HeartButton, HeartTarget};
use crate::menu::{AnchorButton, MenuAnchor, MenuHost, MenuTarget, TrackTarget};
use crate::playback::is_video;

pub(crate) const PAGE_MAX_WIDTH: f32 = 1520.;
pub(crate) const HEADER_HEIGHT: f32 = 381.;
pub(crate) const COLUMN_HEADER_HEIGHT: f32 = 51.;
pub(crate) const ROW_HEIGHT: f32 = 60.;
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
        Column::Number => cell.w(px(36.)).flex_shrink_0().justify_end(),
        Column::Title => cell.flex_grow(4.).flex_basis(px(0.)).min_w(px(200.)),
        Column::Artist | Column::Album => cell.flex_grow(2.).flex_basis(px(0.)).min_w(px(120.)),
        Column::DateAdded => cell.flex_grow(1.).flex_basis(px(0.)).min_w(px(100.)),
        Column::Duration => cell.w(px(72.)).flex_shrink_0().justify_end(),
        Column::Actions => cell.w(px(100.)).flex_shrink_0().justify_end(),
    }
}

pub(crate) fn render_track_grid() -> Div {
    div().w_full().flex().items_center().gap_4().px_4()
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
        return div()
            .flex()
            .items_end()
            .gap(px(3.))
            .h_4()
            .children((0..3u64).map(|bar| {
                div()
                    .w(px(3.))
                    .h_full()
                    .rounded_full()
                    .bg(theme.accent)
                    .with_animation(
                        ElementId::NamedInteger("playing-bar".into(), bar),
                        Animation::new(Duration::from_millis(1000)).repeat(),
                        move |this, delta| {
                            let phase = (delta + bar as f32 * 0.2) % 1.;
                            let scale = 0.3 + 0.7 * (1. - (2. * phase - 1.).abs());
                            this.h(px(16. * scale))
                        },
                    )
            }))
            .into_any_element();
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
        .child("AI")
}

pub(crate) fn render_skeleton_row(has_date_column: bool, theme: &DerivedTheme) -> impl IntoElement {
    let render_bar = |width: DefiniteLength, height: f32, color: Rgba| {
        div().w(width).h(px(height)).rounded(px(4.)).bg(color)
    };
    let faint_color = theme.bg_surface_hover.alpha(0.6);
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
        .child(render_cell(Column::Artist).child(render_bar(relative(0.6), 14., faint_color)))
        .child(render_cell(Column::Album).child(render_bar(relative(0.6), 14., faint_color)))
        .when(has_date_column, |this| {
            this.child(render_cell(Column::DateAdded).child(render_bar(
                relative(0.4),
                14.,
                faint_color,
            )))
        })
        .child(render_cell(Column::Duration).child(render_bar(px(32.).into(), 14., faint_color)))
        .child(render_cell(Column::Actions))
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

fn render_add_to_current(index: usize, on_add: AddHandler, theme: &DerivedTheme) -> Stateful<Div> {
    let group = SharedString::from(format!("track-add-current-{index}"));
    let hover_color = theme.accent;
    div()
        .id(("track-add-current", index))
        .debug_selector(|| format!("track-add-current-{index}"))
        .group(group.clone())
        .p(px(6.))
        .rounded_full()
        .cursor_pointer()
        .tooltip(|window, cx| Tooltip::new("Add to this playlist").build(window, cx))
        .child(
            svg()
                .path("icons/list-plus.svg")
                .size(px(18.))
                .text_color(theme.text_muted)
                .group_hover(group, move |style| style.text_color(hover_color)),
        )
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
    let render_button = |id: ElementId, icon, tooltip| AnchorButton {
        id,
        icon,
        icon_size: 18.,
        padding: 6.,
        tooltip: Some(tooltip),
        color: theme.text_muted,
    };
    let more_button = render_button(
        ("track-more", index).into(),
        "icons/ellipsis.svg",
        "More options",
    )
    .render(theme, move |bounds, window, cx| {
        let target = MenuTarget::Track(Box::new(target.clone()));
        MenuHost::open(target, MenuAnchor::Button(bounds), window, cx);
    });
    let add_button = match on_add {
        Some(on_add) => render_add_to_current(index, on_add, theme).into_any_element(),
        None => render_button(
            ("track-add", index).into(),
            "icons/plus.svg",
            "Add to playlist",
        )
        .render(theme, move |bounds, window, cx| {
            MenuHost::open_playlist_picker(vec![track_id], bounds, window, cx);
        })
        .into_any_element(),
    };
    div()
        .flex()
        .items_center()
        .justify_end()
        .gap_2()
        .when(has_menu, |this| {
            this.child(
                more_button
                    .opacity(0.)
                    .group_hover(group, |style| style.opacity(1.)),
            )
        })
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
