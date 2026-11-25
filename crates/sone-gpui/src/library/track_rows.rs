use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use super::track_list::{
    format_display_title, render_ai_badge, render_cell, render_explicit_badge,
    render_track_actions, render_track_grid, render_track_number, track_cover_id, AddHandler,
    Column,
};
use crate::appearance::{render_tracked_line, DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::format::{format_date_added, format_duration};
use crate::menu::{MenuAnchor, MenuHost, MenuTarget, TrackTarget};
use crate::navigation::{AppView, ViewSelected};
use crate::offline::{render_row_badge, Downloads};
use crate::pages::links::{render_artist_links, ArtistRef};
use crate::playback::{is_video, ContentPrefs, Player};

const UNPLAYABLE_OPACITY: f32 = 0.4;

#[derive(Clone, Copy)]
pub struct TrackColumns {
    pub has_cover: bool,
    pub has_artist: bool,
    pub has_album: bool,
    pub has_date_added: bool,
    pub is_album_numbered: bool,
    pub row_height: Option<f32>,
}

impl TrackColumns {
    pub const PLAYLIST: Self = Self {
        has_cover: true,
        has_artist: true,
        has_album: true,
        has_date_added: false,
        is_album_numbered: false,
        row_height: Some(60.),
    };
    pub const FAVORITES: Self = Self {
        has_cover: true,
        has_artist: true,
        has_album: true,
        has_date_added: true,
        is_album_numbered: false,
        row_height: Some(60.),
    };
    pub const ALBUM: Self = Self {
        has_cover: false,
        has_artist: true,
        has_album: false,
        has_date_added: false,
        is_album_numbered: true,
        row_height: None,
    };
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

pub fn render_track_header(columns: TrackColumns, theme: &DerivedTheme) -> Div {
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
        .child(render_cell(Column::Duration).child(render_label("TIME")))
        .child(render_cell(Column::Actions))
}

fn render_album_link<V: EventEmitter<ViewSelected> + 'static>(
    index: usize,
    track: &TidalTrack,
    theme: &DerivedTheme,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    let hover_text = theme.text_primary;
    let album = track.album.as_ref();
    let view = album.map(|album| AppView::Album {
        album_id: album.id,
        title: album.title.clone(),
    });
    div()
        .id(("album-link", index))
        .min_w_0()
        .text_size(px(14.))
        .font_weight(TypeRole::BodyMedium.weight())
        .text_color(theme.text_muted)
        .truncate()
        .child(album.map(|album| album.title.clone()).unwrap_or_default())
        .when_some(view, |this, view| {
            this.cursor_pointer()
                .hover(move |style| style.text_color(hover_text).underline())
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.stop_propagation();
                    cx.emit(ViewSelected(view.clone()));
                }))
        })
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

pub fn render_track_row<V: EventEmitter<ViewSelected> + 'static>(
    content: RowContent,
    columns: TrackColumns,
    playback: RowPlayback,
    theme: &DerivedTheme,
    cx: &mut Context<V>,
    on_play: impl Fn(&mut V, usize, &mut Window, &mut Context<V>) + 'static,
) -> Stateful<Div> {
    let RowContent {
        index,
        number: number_override,
        target,
        on_add,
    } = content;
    let track = &target.track;
    let is_blocked = ContentPrefs::current(cx).blocks(track);
    let is_playable = !is_blocked && Downloads::global(cx).read(cx).is_playable(track.id, cx);
    let badge = render_row_badge(track.id, theme, cx);
    let menu_target = target.clone();
    let hover_bg = theme.hl_faint;
    let RowPlayback {
        player,
        is_active,
        is_playing_here,
    } = playback;
    let group = SharedString::from(format!("track-row-{index}"));
    let is_video = is_video(track);
    let title_color = if is_active {
        theme.accent
    } else {
        theme.text_primary
    };
    let number = if let Some(number) = number_override {
        number
    } else if columns.is_album_numbered {
        track
            .track_number
            .filter(|number| *number > 0)
            .map_or(index, |number| number as usize - 1)
    } else {
        index
    };
    let artists = collect_track_artist_refs(track);
    let cover_id = track_cover_id(track);
    render_track_grid()
        .id(("track-row", index))
        .debug_selector(|| format!("track-row-{index}"))
        .group(group.clone())
        .py(px(10.))
        .when_some(columns.row_height, |this, height| this.h(px(height)))
        .rounded_md()
        .when(is_active, |this| this.bg(hover_bg))
        .map(|this| match is_playable {
            true => this
                .cursor_pointer()
                .hover(move |style| style.bg(hover_bg))
                .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    if !is_active {
                        on_play(this, index, window, cx);
                    } else if event.click_count() == 1 {
                        player.update(cx, |player, cx| player.toggle_play(cx));
                    }
                })),
            false => this.cursor_default().opacity(UNPLAYABLE_OPACITY),
        })
        .when(!is_blocked, |this| {
            this.on_mouse_down(
                MouseButton::Right,
                move |event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    let target = MenuTarget::Track(Box::new(menu_target.clone()));
                    MenuHost::open(target, MenuAnchor::Cursor(event.position), window, cx);
                },
            )
        })
        .child(render_cell(Column::Number).child(render_track_number(
            number,
            is_active,
            is_playing_here,
            is_playable.then(|| group.clone()),
            theme,
        )))
        .child(
            render_cell(Column::Title)
                .gap_3()
                .when(columns.has_cover, |this| {
                    this.child(
                        div()
                            .relative()
                            .size(px(40.))
                            .flex_shrink_0()
                            .rounded(px(4.))
                            .overflow_hidden()
                            .bg(theme.bg_surface_hover)
                            .child(
                                TidalImage::new(
                                    cover_id.and_then(|id| to_tidal_image_url(id, 160)),
                                    ImageKind::Album,
                                )
                                .rounded(px(4.)),
                            )
                            .when(is_video, |this| {
                                this.child(
                                    div()
                                        .absolute()
                                        .bottom(px(2.))
                                        .right(px(2.))
                                        .size(px(16.))
                                        .rounded(px(4.))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .bg(rgba(0x000000b3))
                                        .child(
                                            svg()
                                                .path("icons/video.svg")
                                                .size(px(10.))
                                                .text_color(rgb(0xffffff)),
                                        ),
                                )
                            }),
                    )
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .justify_center()
                        .min_w_0()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(15.))
                                        .line_height(px(20.6))
                                        .font_weight(if is_active {
                                            TypeRole::TitleSmall.emphasized_weight()
                                        } else {
                                            TypeRole::TitleSmall.weight()
                                        })
                                        .text_color(title_color)
                                        .truncate()
                                        .child(format_display_title(track)),
                                )
                                .when(is_video, |this| this.child(render_video_badge(theme)))
                                .when(track.explicit == Some(true), |this| {
                                    this.child(render_explicit_badge(theme))
                                })
                                .when(track.ai == Some(true), |this| {
                                    this.child(render_ai_badge(theme))
                                }),
                        )
                        .when(!columns.has_artist, |this| {
                            this.child(
                                render_artist_links(
                                    ElementId::NamedInteger("track-sub".into(), index as u64),
                                    &artists,
                                    "Unknown Artist",
                                    theme,
                                    cx,
                                )
                                .text_size(px(13.))
                                .font_weight(TypeRole::BodyMedium.weight())
                                .text_color(theme.text_muted),
                            )
                        }),
                )
                .children(badge),
        )
        .when(columns.has_artist, |this| {
            this.child(
                render_cell(Column::Artist).child(
                    render_artist_links(
                        ElementId::NamedInteger("track-artist".into(), index as u64),
                        &artists,
                        "Unknown Artist",
                        theme,
                        cx,
                    )
                    .text_size(px(14.))
                    .font_weight(TypeRole::BodyMedium.weight())
                    .text_color(theme.text_muted),
                ),
            )
        })
        .when(columns.has_album, |this| {
            this.child(render_cell(Column::Album).child(render_album_link(index, track, theme, cx)))
        })
        .when(columns.has_date_added, |this| {
            this.child(
                render_cell(Column::DateAdded).child(
                    div()
                        .text_size(px(14.))
                        .font_weight(TypeRole::BodyMedium.weight())
                        .text_color(theme.text_muted)
                        .truncate()
                        .child(
                            track
                                .date_added
                                .as_deref()
                                .map(format_date_added)
                                .unwrap_or_default(),
                        ),
                ),
            )
        })
        .child(
            render_cell(Column::Duration)
                .text_size(px(14.))
                .font_weight(TypeRole::BodyMedium.weight())
                .text_color(theme.text_muted)
                .child(format_duration(track.duration)),
        )
        .child(render_cell(Column::Actions).child(render_track_actions(
            group,
            index,
            target.clone(),
            on_add,
            !is_blocked,
            theme,
        )))
}

fn render_video_badge(theme: &DerivedTheme) -> impl IntoElement {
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
