use gpui_kit::*;
use serde_json::Value;
use tidal_client::tidal_api::TidalTrack;

use super::api;
use super::detail_header::page_sticky_height;
use super::loading::{request, LoadState, PageError};
use super::measure::MeasuredSize;
use super::play::{parse_tracks, play_shuffled, play_tracks};
use super::track_focus::TrackFocus;
use super::view_all::parse_artist_page_items;
use super::PageScroll;
use crate::navigation::ViewSelected;
use crate::playback::{PlaybackSource, Player};

const PAGE_SIZE: u32 = 50;
const LOAD_MORE_DISTANCE: f32 = 200.;
const SKELETON_ROWS: usize = 10;
const TITLE: &str = "Popular tracks";

pub struct ArtistTracksView {
    artist_id: u64,
    artist_name: String,
    player: Entity<Player>,
    state: LoadState<()>,
    tracks: Vec<TidalTrack>,
    has_more: bool,
    next_offset: u32,
    is_loading_more: bool,
    scroll: PageScroll,
    header_size: MeasuredSize,
    tracks_size: MeasuredSize,
    focus: TrackFocus,
    _tasks: Vec<Task<()>>,
}

impl EventEmitter<ViewSelected> for ArtistTracksView {}

pub fn parse_page_tracks(raw: &Value) -> Vec<TidalTrack> {
    parse_tracks(&parse_artist_page_items(raw))
        .into_iter()
        .map(|mut track| {
            track.backfill_artist();
            track
        })
        .collect()
}

impl ArtistTracksView {
    pub fn new(
        artist_id: u64,
        artist_name: String,
        player: Entity<Player>,
        scroll: PageScroll,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut view = Self {
            artist_id,
            artist_name,
            player,
            state: LoadState::Loading,
            tracks: Vec::new(),
            has_more: false,
            next_offset: 0,
            is_loading_more: false,
            scroll,
            header_size: MeasuredSize::default(),
            tracks_size: MeasuredSize::default(),
            focus: TrackFocus::default(),
            _tasks: Vec::new(),
        };
        view.fetch(0, cx);
        view
    }

    pub fn with_track_focus(mut self, track_id: Option<u64>) -> Self {
        self.focus = TrackFocus::new(track_id);
        self
    }

    fn fetch(&mut self, offset: u32, cx: &mut Context<Self>) {
        let artist_id = self.artist_id;
        let task = request(
            cx,
            move |client| api::fetch_artist_top_tracks(client, artist_id, offset, PAGE_SIZE),
            move |this, result, cx| this.apply(offset, result, cx),
        );
        self._tasks.push(task);
    }

    fn apply(&mut self, offset: u32, result: Result<Value, PageError>, cx: &mut Context<Self>) {
        self.is_loading_more = false;
        match result {
            Ok(raw) => {
                let page = parse_page_tracks(&raw);
                let item_count = parse_artist_page_items(&raw).len() as u32;
                self.next_offset += item_count;
                self.has_more = item_count >= PAGE_SIZE;
                self.tracks.extend(page);
                self.state = LoadState::Ready(());
            }
            Err(error) if offset == 0 => self.state = LoadState::Failed(error),
            Err(error) => {
                self.has_more = false;
                log::warn!("[artist-tracks] more tracks failed: {}", error.message)
            }
        }
        self.start_track_focus(cx);
        cx.notify();
    }

    fn start_track_focus(&mut self, cx: &mut Context<Self>) {
        let Some(track_id) = self.focus.requested_id() else {
            return;
        };
        let is_present = self.tracks.iter().any(|track| track.id == track_id);
        let is_waiting = !is_present && self.has_more && matches!(self.state, LoadState::Ready(()));
        if is_waiting && self.scroll.0.offset().y == px(0.) {
            self.load_more(cx);
            return;
        }
        let top_inset = page_sticky_height(cx);
        self.focus.start(is_present, &self.scroll.0, top_inset, cx);
    }

    fn load_more(&mut self, cx: &mut Context<Self>) {
        if self.is_loading_more || !self.has_more {
            return;
        }
        self.is_loading_more = true;
        let offset = self.next_offset;
        self.fetch(offset, cx);
        cx.notify();
    }

    fn source_id(&self) -> String {
        self.artist_id.to_string()
    }

    fn play(&mut self, start_id: Option<u64>, is_shuffled: bool, cx: &mut Context<Self>) {
        let tracks = self.tracks.clone();
        let source = PlaybackSource {
            kind: "artist-tracks".into(),
            id: self.source_id(),
            name: self.artist_name.clone(),
        };
        if is_shuffled {
            play_shuffled(&self.player, tracks, source, cx);
        } else {
            play_tracks(&self.player, tracks, start_id, source, cx);
        }
    }
}

mod sticky_header;
mod view;

#[cfg(test)]
mod tests;
