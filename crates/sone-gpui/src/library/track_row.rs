use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use super::track_links::{render_album_link, render_artist_links};
use super::track_list::{
    format_display_title, render_cell, render_explicit_badge, render_track_actions,
    render_track_grid, render_track_number, Column, ROW_HEIGHT,
};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::format::{format_date_added, format_duration};
use crate::menu::{MenuAnchor, MenuHost, MenuTarget, TrackTarget};
use crate::navigation::ViewSelected;
use crate::offline::{render_row_badge, Downloads};
use crate::playback::Player;

const UNPLAYABLE_OPACITY: f32 = 0.4;

pub(super) struct TrackRow {
    pub(super) index: usize,
    pub(super) number: usize,
    pub(super) target: TrackTarget,
    pub(super) has_date_column: bool,
    pub(super) is_active: bool,
    pub(super) is_playing_here: bool,
}

impl TrackRow {
    pub(super) fn new(index: usize, target: TrackTarget, player: &Player) -> Self {
        let is_active = player.current_track().map(|t| t.id) == Some(target.track.id);
        Self {
            index,
            number: index,
            target,
            has_date_column: true,
            is_active,
            is_playing_here: is_active && player.is_playing(),
        }
    }

    pub(super) fn render<V: EventEmitter<ViewSelected>>(
        self,
        theme: &DerivedTheme,
        cx: &mut Context<V>,
        on_play: impl Fn(&mut V, usize, &mut Context<V>) + 'static,
    ) -> Stateful<Div> {
        let index = self.index;
        let is_active = self.is_active;
        let is_playable = Downloads::global(cx)
            .read(cx)
            .is_playable(self.target.track.id, cx);
        let badge = render_row_badge(self.target.track.id, theme, cx);
        let track = &self.target.track;
        let hover_bg = theme.hl_faint;
        let group = SharedString::from(format!("track-row-{index}"));
        let menu_target = self.target.clone();
        render_track_grid()
            .id(("track-row", index))
            .debug_selector(|| format!("track-row-{index}"))
            .group(group.clone())
            .h(px(ROW_HEIGHT))
            .rounded_md()
            .when(is_active, |this| this.bg(hover_bg))
            .map(|this| match is_playable {
                true => this
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover_bg))
                    .on_click(cx.listener(move |this, _, _, cx| on_play(this, index, cx))),
                false => this.cursor_default().opacity(UNPLAYABLE_OPACITY),
            })
            .on_mouse_down(
                MouseButton::Right,
                move |event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    let target = MenuTarget::Track(Box::new(menu_target.clone()));
                    MenuHost::open(target, MenuAnchor::Cursor(event.position), window, cx);
                },
            )
            .child(render_cell(Column::Number).child(render_track_number(
                self.number,
                is_active,
                self.is_playing_here,
                is_playable.then(|| group.clone()),
                theme,
            )))
            .child(render_title_cell(track, is_active, theme).children(badge))
            .child(render_cell(Column::Artist).child(render_artist_links(track, theme, cx)))
            .child(render_cell(Column::Album).child(render_album_link(track, theme, cx)))
            .when(self.has_date_column, |this| {
                this.child(render_date_cell(track, theme))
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
                self.target.clone(),
                theme,
            )))
    }
}

fn render_title_cell(track: &TidalTrack, is_active: bool, theme: &DerivedTheme) -> Div {
    let title_color = if is_active {
        theme.accent
    } else {
        theme.text_primary
    };
    render_cell(Column::Title)
        .gap_3()
        .child(
            div()
                .size(px(40.))
                .flex_shrink_0()
                .rounded(px(4.))
                .overflow_hidden()
                .bg(theme.bg_surface_hover)
                .child(TidalImage::new(
                    track
                        .album
                        .as_ref()
                        .and_then(|album| album.cover.as_deref())
                        .and_then(|id| to_tidal_image_url(id, 160)),
                    ImageKind::Album,
                )),
        )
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
                .when(track.explicit == Some(true), |this| {
                    this.child(render_explicit_badge(theme))
                }),
        )
}

fn render_date_cell(track: &TidalTrack, theme: &DerivedTheme) -> Div {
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
    )
}
