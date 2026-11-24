mod header;
mod links;
mod rows;

use std::rc::Rc;

use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{v_virtual_list, VirtualListScrollHandle};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use super::track_list::{COLUMN_HEADER_HEIGHT, HEADER_HEIGHT, ROW_HEIGHT};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::backend::AppState;
use crate::navigation::{PlaylistSummary, ViewSelected};
use crate::playback::{is_video, PlaybackSource, Player};

const PAGE_SIZE: u32 = 100;
const SKELETON_ROW_COUNT: usize = 10;
const LEADING_ITEM_COUNT: usize = 2;

pub struct PlaylistView {
    playlist: PlaylistSummary,
    is_user_playlist: bool,
    tracks: Vec<TidalTrack>,
    is_loading: bool,
    error: Option<SharedString>,
    player: Entity<Player>,
    scroll_handle: VirtualListScrollHandle,
    _load_task: Option<Task<()>>,
    _player_observation: Subscription,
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
        Self {
            playlist,
            is_user_playlist,
            tracks: Vec::new(),
            is_loading: true,
            error: None,
            player,
            scroll_handle: VirtualListScrollHandle::new(),
            _load_task: None,
            _player_observation: player_observation,
        }
    }

    pub fn load_tracks(&mut self, cx: &mut Context<Self>) {
        let playlist_id = self.playlist.uuid.clone();
        self._load_task = Some(cx.spawn(async move |this, cx| {
            let mut offset = 0;
            loop {
                let page = cx.read_global(|state: &AppState, _| {
                    let client = state.tidal_client.clone();
                    let playlist_id = playlist_id.clone();
                    state.spawn(async move {
                        client
                            .lock()
                            .await
                            .get_playlist_tracks_page(&playlist_id, offset, PAGE_SIZE, None, None)
                            .await
                    })
                });
                let page = match page
                    .await
                    .and_then(|result| result.map_err(|e| e.to_string()))
                {
                    Ok(page) => page,
                    Err(message) => {
                        log::warn!("[playlist] tracks failed to load: {message}");
                        this.update(cx, |this, cx| {
                            this.error = Some(message.into());
                            cx.notify();
                        })
                        .ok();
                        break;
                    }
                };
                let page_offset = offset as usize;
                let fetched = page.items.len() as u32;
                offset += fetched;
                let is_done = fetched == 0 || offset >= page.total_number_of_items;
                let is_updated = this
                    .update(cx, |this, cx| {
                        let source_id = this.playlist.uuid.clone();
                        this.player.update(cx, |player, _| {
                            player.append_to_queue(&source_id, page_offset, &page.items)
                        });
                        this.tracks.extend(page.items);
                        if is_done {
                            this.is_loading = false;
                        }
                        cx.notify();
                    })
                    .is_ok();
                if is_done || !is_updated {
                    break;
                }
            }
            this.update(cx, |this, cx| {
                this.is_loading = false;
                cx.notify();
            })
            .ok();
        }));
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
        if let Some(index) = self.tracks.iter().position(|track| !is_video(track)) {
            self.play_from(index, cx);
        }
    }

    fn play_from(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.tracks.get(index).is_some_and(is_video) {
            return;
        }
        let queue = self.tracks.clone();
        let source = PlaybackSource {
            id: self.playlist.uuid.clone(),
            name: self.playlist.title.clone().into(),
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
                                row => this.render_track_row(row - LEADING_ITEM_COUNT, &theme, cx),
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
