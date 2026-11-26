mod failure;
mod header;
mod header_actions;
mod loading;
mod queue_feed;
mod recommendations;
mod recommended;
mod rows;
mod sort;

use std::rc::Rc;

use gpui_kit::component::{v_virtual_list, VirtualListScrollHandle};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sone_sync::PlaylistItemRef;
use tidal_client::tidal_api::TidalTrack;

use super::track_list::{COLUMN_HEADER_HEIGHT, HEADER_HEIGHT, ROW_HEIGHT};
use crate::appearance::{render_scrollbar, DerivedTheme, TypeRole, SCROLLBAR_WIDTH};
use crate::collection::Library;
use crate::library::filter_input::{is_match, FilterChanged, FilterInput, FILTER_HEIGHT};
use crate::library::track_sort::TrackSort;
use crate::menu::{PlaylistContext, TrackTarget};
use crate::navigation::{PlaylistSummary, ViewSelected};
use crate::offline::Downloads;
use crate::pages::detail_header::HeaderMetrics;
use crate::pages::loading::PageError;
use crate::pages::measure::MeasuredSize;
use crate::pages::page::render_list_backdrop;
use crate::pages::skeleton::{render_detail_skeleton, DetailKind};
use crate::playback::{is_video, PlaybackSource, Player};
use crate::smooth_scroll::SmoothScroll;

use recommendations::Recommendations;

const LEADING_ITEM_COUNT: usize = 3;

pub struct PlaylistView {
    playlist: PlaylistSummary,
    is_user_playlist: bool,
    tracks: Vec<TidalTrack>,
    filter: Entity<FilterInput>,
    query: String,
    matches: Vec<usize>,
    sort: Option<TrackSort>,
    server_indices: Vec<u32>,
    etag: Option<String>,
    is_loading: bool,
    is_from_store: bool,
    sync_count: usize,
    queued_offset: u32,
    error: Option<PageError>,
    recommendations: Recommendations,
    player: Entity<Player>,
    scroll_handle: VirtualListScrollHandle,
    smooth_scroll: SmoothScroll,
    header_size: MeasuredSize,
    _load_task: Option<Task<()>>,
    _summary_task: Option<Task<()>>,
    _sort_task: Option<Task<()>>,
    _recommendations_task: Option<Task<()>>,
    _player_observation: Subscription,
    _library_observation: Subscription,
    _downloads_observation: Subscription,
    _library_subscriptions: [Subscription; 2],
    _filter_subscription: Subscription,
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
        let scroll_handle = VirtualListScrollHandle::new();
        let filter = cx.new(|_| FilterInput::new("Filter playlist on title, artist or album"));
        let filter_subscription = cx.subscribe(&filter, |this, filter, _: &FilterChanged, cx| {
            this.query = filter.read(cx).query().to_string();
            this.refresh_matches();
            cx.notify();
        });
        let mut view = Self {
            playlist,
            is_user_playlist,
            tracks: Vec::new(),
            filter,
            query: String::new(),
            matches: Vec::new(),
            sort: None,
            server_indices: Vec::new(),
            etag: None,
            is_loading: true,
            is_from_store: false,
            sync_count: library.read(cx).sync_count(),
            queued_offset: 0,
            error: None,
            recommendations: Recommendations::default(),
            player,
            smooth_scroll: SmoothScroll::new(scroll_handle.base_handle()),
            scroll_handle,
            header_size: MeasuredSize::default(),
            _load_task: None,
            _summary_task: None,
            _sort_task: None,
            _recommendations_task: None,
            _player_observation: player_observation,
            _library_observation: library_observation,
            _downloads_observation: cx.observe(&Downloads::global(cx), |_, _, cx| cx.notify()),
            _library_subscriptions: library_subscriptions,
            _filter_subscription: filter_subscription,
        };
        view.restore_sort(cx);
        cx.on_release(|this, cx| this.feed_queue_after_release(cx))
            .detach();
        view
    }

    pub fn scroll_handle(&self) -> &ScrollHandle {
        self.scroll_handle.base_handle()
    }

    fn build_menu_target(&self, index: usize, track: &TidalTrack) -> TrackTarget {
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

    fn refresh_matches(&mut self) {
        self.matches = if self.query.is_empty() {
            Vec::new()
        } else {
            (0..self.tracks.len())
                .filter(|position| is_match(&self.tracks[*position], &self.query))
                .collect()
        };
    }

    fn row_count(&self) -> usize {
        if self.query.is_empty() {
            self.tracks.len()
        } else {
            self.matches.len()
        }
    }

    fn resolve_position(&self, row: usize) -> usize {
        if self.query.is_empty() {
            row
        } else {
            self.matches.get(row).copied().unwrap_or(usize::MAX)
        }
    }

    fn item_sizes(&self, cx: &App) -> Rc<Vec<Size<Pixels>>> {
        let metrics = HeaderMetrics::PLAYLIST.resolve(cx);
        let header_height = match metrics.is_stacked() {
            true => self
                .header_size
                .get()
                .map(|size| f32::from(size.height))
                .unwrap_or(metrics.measure_height(HEADER_HEIGHT, 0.)),
            false => metrics.measure_height(HEADER_HEIGHT, 0.),
        };
        let mut sizes = vec![
            size(px(0.), px(header_height)),
            size(px(0.), px(FILTER_HEIGHT + metrics.row_bottom())),
            size(
                px(0.),
                px(match metrics.is_stacked() {
                    true => 0.,
                    false => COLUMN_HEADER_HEIGHT,
                }),
            ),
        ];
        sizes.extend((0..self.row_count()).map(|_| size(px(0.), px(ROW_HEIGHT))));
        sizes.extend(
            self.recommended_item_sizes(cx)
                .into_iter()
                .map(|height| size(px(0.), height)),
        );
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
        if self.tracks.is_empty() {
            if self.is_loading {
                return render_detail_skeleton(DetailKind::Playlist, &theme).into_any_element();
            }
            if let Some(error) = &self.error {
                return self.render_failure(error, &theme, cx);
            }
        }
        let view = cx.entity();
        div()
            .relative()
            .size_full()
            .child(render_list_backdrop(
                &theme,
                self.scroll_handle.base_handle().offset().y,
                self.item_sizes(cx).iter().map(|size| size.height).sum(),
            ))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .bottom_0()
                    .right_0()
                    .child(
                        v_virtual_list(
                            view,
                            "playlist-tracks",
                            self.item_sizes(cx),
                            move |this, range, window, cx| {
                                range
                                    .map(|item| match item {
                                        0 => this.render_header(&theme, window, cx),
                                        1 => this.render_filter(cx),
                                        2 => this.render_column_header(&theme, cx),
                                        item => {
                                            let row = item - LEADING_ITEM_COUNT;
                                            match row.checked_sub(this.row_count()) {
                                                None => this.render_row(row, &theme, cx),
                                                Some(offset) => this.render_recommended_item(
                                                    this.resolve_recommended_item(offset),
                                                    &theme,
                                                    cx,
                                                ),
                                            }
                                        }
                                    })
                                    .map(|element| {
                                        div()
                                            .pr(px(SCROLLBAR_WIDTH))
                                            .child(element)
                                            .into_any_element()
                                    })
                                    .collect()
                            },
                        )
                        .track_scroll(&self.scroll_handle)
                        .size_full(),
                    ),
            )
            .child(self.smooth_scroll.render_listener())
            .child(render_scrollbar(&self.scroll_handle, &theme))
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
                        .child(error.message.clone()),
                )
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod recommended_tests;
#[cfg(test)]
mod sort_tests;
#[cfg(test)]
mod state_tests;
#[cfg(test)]
mod tests;
