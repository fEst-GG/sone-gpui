use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use super::{render_video_badge, RowPlayback, RowProps, UNPLAYABLE_OPACITY};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::format::format_date_added;
use crate::format::format_duration;
use crate::library::track_list::{
    format_display_title, render_ai_badge, render_cell, render_explicit_badge,
    render_track_actions, render_track_grid, render_track_number, Column,
};
use crate::menu::{MenuAnchor, MenuHost, MenuTarget};
use crate::navigation::{AppView, ViewSelected};
use crate::offline::render_row_badge;
use crate::pages::links::render_artist_links;
use crate::playlist_drop::{make_draggable, PlaylistDrag};
use crate::video::VideoPlayer;

fn render_album_link<V: EventEmitter<ViewSelected> + 'static>(
    index: usize,
    track: &TidalTrack,
    theme: &DerivedTheme,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    let hover_text = theme.text_primary;
    let album = track.album.as_ref();
    let view = album.map(|album| AppView::focus_track(album.id, album.title.clone(), track.id));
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

pub(super) fn render_desktop_row<V: EventEmitter<ViewSelected> + 'static>(
    props: RowProps,
    cx: &mut Context<V>,
    on_play: impl Fn(&mut V, usize, &mut Window, &mut Context<V>) + 'static,
) -> Stateful<Div> {
    let RowProps {
        index,
        number_override,
        columns,
        playback,
        theme,
        target,
        on_add,
        is_blocked,
        is_playable,
        is_video,
        artists,
        cover_id,
    } = props;
    let track = &target.track;
    let badge = render_row_badge(track.id, &theme, cx);
    let menu_target = target.clone();
    let video = is_video.then(|| track.clone());
    let drag = PlaylistDrag::for_track(track);
    let hover_bg = theme.hl_faint;
    let RowPlayback {
        player,
        is_active,
        is_playing_here,
    } = playback;
    let group = SharedString::from(format!("track-row-{index}"));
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
                    if let Some(video) = &video {
                        VideoPlayer::open_global(video.clone(), cx);
                    } else if !is_active {
                        on_play(this, index, window, cx);
                    } else if event.click_count() == 1 {
                        player.update(cx, |player, cx| player.toggle_play(cx));
                    }
                })),
            false => this.cursor_default().opacity(UNPLAYABLE_OPACITY),
        })
        .when(!is_blocked, |this| {
            make_draggable(this, drag).on_mouse_down(
                MouseButton::Right,
                move |event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    let target = MenuTarget::Track(Box::new(menu_target.clone()));
                    MenuHost::open(target, MenuAnchor::Cursor(event.position), window, cx);
                },
            )
        })
        .child(
            render_cell(Column::Number)
                .debug_selector(|| format!("track-number-{index}"))
                .child(render_track_number(
                    number,
                    is_active,
                    is_playing_here,
                    is_playable.then(|| group.clone()),
                    &theme,
                )),
        )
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
                                    cover_id
                                        .as_deref()
                                        .and_then(|id| to_tidal_image_url(id, 160)),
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
                                .when(is_video, |this| this.child(render_video_badge(&theme)))
                                .when(track.explicit == Some(true), |this| {
                                    this.child(render_explicit_badge(&theme))
                                })
                                .when(track.ai == Some(true), |this| {
                                    this.child(render_ai_badge(&theme))
                                }),
                        )
                        .when(!columns.has_artist, |this| {
                            this.child(
                                render_artist_links(
                                    ElementId::NamedInteger("track-sub".into(), index as u64),
                                    &artists,
                                    "Unknown Artist",
                                    &theme,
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
                        &theme,
                        cx,
                    )
                    .text_size(px(14.))
                    .font_weight(TypeRole::BodyMedium.weight())
                    .text_color(theme.text_muted),
                ),
            )
        })
        .when(columns.has_album, |this| {
            this.child(
                render_cell(Column::Album).child(render_album_link(index, track, &theme, cx)),
            )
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
        .when(columns.has_duration, |this| {
            this.child(
                render_cell(Column::Duration)
                    .debug_selector(|| format!("track-duration-{index}"))
                    .text_size(px(14.))
                    .font_weight(TypeRole::BodyMedium.weight())
                    .text_color(theme.text_muted)
                    .child(format_duration(track.duration)),
            )
        })
        .child(render_cell(Column::Actions).child(render_track_actions(
            group,
            index,
            target.clone(),
            on_add,
            !is_blocked,
            &theme,
        )))
}
