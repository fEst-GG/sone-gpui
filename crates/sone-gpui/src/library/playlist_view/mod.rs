mod header;
mod header_actions;
mod loading;
mod rows;

pub(crate) use header_actions::HeaderAction;

use std::rc::Rc;

use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{v_virtual_list, VirtualListScrollHandle};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sone_sync::PlaylistItemRef;
use tidal_client::tidal_api::TidalTrack;

use super::track_list::{COLUMN_HEADER_HEIGHT, HEADER_HEIGHT, ROW_HEIGHT};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::collection::Library;
use crate::menu::{PlaylistContext, TrackTarget};
use crate::navigation::{PlaylistSummary, ViewSelected};
use crate::offline::Downloads;
use crate::playback::{is_video, PlaybackSource, Player};

const SKELETON_ROW_COUNT: usize = 10;
const LEADING_ITEM_COUNT: usize = 2;

pub struct PlaylistView {
    playlist: PlaylistSummary,
    is_user_playlist: bool,
    tracks: Vec<TidalTrack>,
    server_indices: Vec<u32>,
    etag: Option<String>,
    is_loading: bool,
    is_from_store: bool,
    sync_count: usize,
    error: Option<SharedString>,
    player: Entity<Player>,
    scroll_handle: VirtualListScrollHandle,
    _load_task: Option<Task<()>>,
    _summary_task: Option<Task<()>>,
    _player_observation: Subscription,
    _library_observation: Subscription,
    _downloads_observation: Subscription,
    _library_subscriptions: [Subscription; 2],
}

impl EventEmitter<ViewSelected> for PlaylistView {}

impl PlaylistView {
    pub fn new(
        playlist: PlaylistSummary,
        is_user_playlist: bool,
        player: Entity<Player>,
        cx: &mut Context<Self>,
    ) -> Self {
        let player_observation = cx.observe(&player, |_, _, cx| cx.notify());
        let library = Library::global(cx);
        let library_observation = cx.observe(&library, |this: &mut Self, library, cx| {
            let sync_count = library.read(cx).sync_count();
            this.follow_sync(sync_count, cx);
            cx.notify();
        });
        let library_subscriptions = [
            cx.subscribe(&library, |this, _, change, cx| {
                this.handle_change(change, cx);
            }),
            cx.subscribe(&library, |this, _, removal, cx| {
                this.handle_removal(removal, cx);
            }),
        ];
        Self {
            playlist,
            is_user_playlist,
            tracks: Vec::new(),
            server_indices: Vec::new(),
            etag: None,
            is_loading: true,
            is_from_store: false,
            sync_count: library.read(cx).sync_count(),
            error: None,
            player,
            scroll_handle: VirtualListScrollHandle::new(),
            _load_task: None,
            _summary_task: None,
            _player_observation: player_observation,
            _library_observation: library_observation,
            _downloads_observation: cx.observe(&Downloads::global(cx), |_, _, cx| cx.notify()),
            _library_subscriptions: library_subscriptions,
        }
    }

    fn menu_target(&self, index: usize, track: &TidalTrack) -> TrackTarget {
        let item = self
            .server_indices
            .get(index)
            .map(|server_index| PlaylistItemRef {
                index: *server_index,
                track_id: track.id,
                etag: self.etag.clone(),
            });
        TrackTarget {
            track: track.clone(),
            playlist: item
                .filter(|_| self.is_user_playlist)
                .map(|item| PlaylistContext {
                    uuid: self.playlist.uuid.clone(),
                    item,
                }),
        }
    }

    fn row_count(&self) -> usize {
        if self.tracks.is_empty() && self.is_loading {
            SKELETON_ROW_COUNT
        } else {
            self.tracks.len()
        }
    }

    fn item_sizes(&self) -> Rc<Vec<Size<Pixels>>> {
        let mut sizes = vec![
            size(px(0.), px(HEADER_HEIGHT)),
            size(px(0.), px(COLUMN_HEADER_HEIGHT)),
        ];
        sizes.extend((0..self.row_count()).map(|_| size(px(0.), px(ROW_HEIGHT))));
        Rc::new(sizes)
    }

    fn play_first(&mut self, cx: &mut Context<Self>) {
        let downloads = Downloads::global(cx).read(cx);
        let first = self
            .tracks
            .iter()
            .position(|track| !is_video(track) && downloads.is_playable(track.id, cx));
        if let Some(index) = first {
            self.play_from(index, cx);
        }
    }

    fn play_shuffled(&mut self, cx: &mut Context<Self>) {
        let queue = self.tracks.clone();
        let source = PlaybackSource {
            kind: "playlist".into(),
            id: self.playlist.uuid.clone(),
            name: self.playlist.title.clone(),
        };
        self.player
            .update(cx, |player, cx| player.play_all(queue, source, true, cx));
    }

    fn play_from(&mut self, index: usize, cx: &mut Context<Self>) {
        let is_unplayable = self.tracks.get(index).is_none_or(|track| {
            let downloads = Downloads::global(cx).read(cx);
            is_video(track) || !downloads.is_playable(track.id, cx)
        });
        if is_unplayable {
            return;
        }
        let queue = self.tracks.clone();
        let source = PlaybackSource {
            kind: "playlist".into(),
            id: self.playlist.uuid.clone(),
            name: self.playlist.title.clone(),
        };
        self.player
            .update(cx, |player, cx| player.play_queue(queue, index, source, cx));
    }
}

impl Render for PlaylistView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let view = cx.entity();
        div()
            .relative()
            .size_full()
            .bg(linear_gradient(
                180.,
                linear_color_stop(theme.bg_surface, 0.),
                linear_color_stop(theme.bg_base, 1.),
            ))
            .child(
                v_virtual_list(
                    view,
                    "playlist-tracks",
                    self.item_sizes(),
                    move |this, range, _, cx| {
                        range
                            .map(|item| match item {
                                0 => this.render_header(&theme, cx),
                                1 => this.render_column_header(&theme),
                                row => this.render_row(row - LEADING_ITEM_COUNT, &theme, cx),
                            })
                            .collect()
                    },
                )
                .track_scroll(&self.scroll_handle)
                .size_full(),
            )
            .child(Scrollbar::vertical(&self.scroll_handle))
            .when_some(self.error.clone(), |this, error| {
                this.child(
                    div()
                        .absolute()
                        .bottom_4()
                        .left_8()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .bg(theme.bg_surface)
                        .text_size(px(14.))
                        .font_weight(TypeRole::BodyMedium.weight())
                        .text_color(theme.text_muted)
                        .child(error),
                )
            })
    }
}

#[cfg(test)]
mod tests;
