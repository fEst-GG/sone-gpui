mod header;
mod sticky_header;
mod view;

use gpui_kit::*;
use serde_json::Value;
use tidal_client::tidal_api::{FavoriteKind, TidalTrack};

use super::card_row::{CardRow, RowSpec};
use super::detail_header::page_sticky_height;
use super::json::JsonExt;
use super::loading::{request, LoadState, PageError};
use super::measure::MeasuredSize;
use super::play::{parse_tracks, play_shuffled, play_tracks};
use super::track_focus::TrackFocus;
use super::{api, PageScroll};
use crate::collection::HeartTarget;
use crate::navigation::{AppView, ViewSelected};
use crate::playback::{PlaybackSource, Player};

pub struct AlbumData {
    pub album: Value,
    pub tracks: Vec<TidalTrack>,
    pub copyright: Option<String>,
    pub sections: Vec<Entity<CardRow>>,
}

pub struct AlbumView {
    album_id: u64,
    title_hint: String,
    player: Entity<Player>,
    state: LoadState<AlbumData>,
    scroll: PageScroll,
    header_size: MeasuredSize,
    tracks_size: MeasuredSize,
    leading_size: MeasuredSize,
    focus: TrackFocus,
    _task: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ViewSelected> for AlbumView {}

impl AlbumView {
    pub fn new(
        album_id: u64,
        title_hint: String,
        player: Entity<Player>,
        scroll: PageScroll,
        focus_track_id: Option<u64>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            album_id,
            title_hint,
            player,
            state: LoadState::Loading,
            scroll,
            header_size: MeasuredSize::default(),
            tracks_size: MeasuredSize::default(),
            leading_size: MeasuredSize::default(),
            focus: TrackFocus::new(focus_track_id),
            _task: Some(Self::request_page(album_id, cx)),
            _subscriptions: Vec::new(),
        }
    }

    fn request_page(album_id: u64, cx: &mut Context<Self>) -> Task<()> {
        request(
            cx,
            move |client| api::fetch_album_page(client, album_id),
            |this, result, cx| this.apply(result, cx),
        )
    }

    fn retry(&mut self, cx: &mut Context<Self>) {
        self.state = LoadState::Loading;
        self._task = Some(Self::request_page(self.album_id, cx));
        cx.notify();
    }

    fn apply(&mut self, result: Result<Value, PageError>, cx: &mut Context<Self>) {
        self.state = match result {
            Err(error) => {
                log::warn!(
                    "[album] {} failed to load: {}",
                    self.album_id,
                    error.message
                );
                LoadState::Failed(error)
            }
            Ok(page) => LoadState::Ready(self.read_page(&page, cx)),
        };
        self.start_track_focus(cx);
        cx.notify();
    }

    fn start_track_focus(&mut self, cx: &mut Context<Self>) {
        let LoadState::Ready(data) = &self.state else {
            return;
        };
        let is_present = data
            .tracks
            .iter()
            .any(|track| Some(track.id) == self.focus.requested_id());
        let top_inset = page_sticky_height(cx);
        self.focus.start(is_present, &self.scroll.0, top_inset, cx);
    }

    fn read_page(&mut self, page: &Value, cx: &mut Context<Self>) -> AlbumData {
        let album = page.object("album").cloned().unwrap_or(Value::Null);
        let artist_id = album
            .object("artist")
            .and_then(|artist| artist.count("id"))
            .or_else(|| {
                album
                    .list("artists")
                    .first()
                    .and_then(|artist| artist.count("id"))
            });
        let mut sections = Vec::new();
        for (index, section) in page.list("sections").iter().enumerate() {
            let items = section.list("items").to_vec();
            if items.is_empty() {
                continue;
            }
            let title = section.text("title").unwrap_or_default().to_string();
            let spec = RowSpec {
                view_all: section.text("apiPath").map(|api_path| AppView::ViewAll {
                    title: title.clone(),
                    api_path: api_path.to_string(),
                    artist_id: None,
                }),
                title,
                header: None,
                section_type: section.text("sectionType").map(str::to_string),
                items,
                artist_id,
                is_inset: true,
                has_play_buttons: true,
            };
            let player = self.player.clone();
            let row = cx.new(|_| CardRow::new(format!("album-section-{index}"), spec, player));
            self._subscriptions
                .push(cx.subscribe(&row, |_, _, event: &ViewSelected, cx| {
                    cx.emit(ViewSelected(event.0.clone()))
                }));
            sections.push(row);
        }
        AlbumData {
            tracks: parse_tracks(page.list("tracks")),
            copyright: page.text("copyright").map(str::to_string),
            album,
            sections,
        }
    }

    fn heart_target(&self) -> HeartTarget {
        HeartTarget {
            kind: FavoriteKind::Album,
            id: self.album_id.to_string(),
            item: match &self.state {
                LoadState::Ready(data) => Some(data.album.clone()),
                _ => None,
            },
        }
    }

    fn title(&self) -> String {
        match &self.state {
            LoadState::Ready(data) => data
                .album
                .text("title")
                .filter(|title| !title.is_empty())
                .unwrap_or(&self.title_hint)
                .to_string(),
            _ => self.title_hint.clone(),
        }
    }

    fn source(&self) -> PlaybackSource {
        PlaybackSource {
            kind: "album".into(),
            id: self.album_id.to_string(),
            name: self.title(),
        }
    }

    pub(super) fn play(
        &mut self,
        start_id: Option<u64>,
        is_shuffled: bool,
        cx: &mut Context<Self>,
    ) {
        let LoadState::Ready(data) = &self.state else {
            return;
        };
        let tracks = data.tracks.clone();
        if is_shuffled {
            play_shuffled(&self.player, tracks, self.source(), cx);
        } else {
            play_tracks(&self.player, tracks, start_id, self.source(), cx);
        }
    }
}

#[cfg(test)]
mod tests;
