use gpui_kit::*;
use serde_json::Value;
use tidal_client::tidal_api::{FavoriteKind, TidalTrack};

use super::api;
use super::detail_header::page_sticky_height;
use super::json::JsonExt;
use super::links::ArtistRef;
use super::loading::{request, LoadState, PageError};
use super::measure::MeasuredSize;
use super::play::{parse_tracks, play_shuffled, play_tracks};
use super::track_focus::TrackFocus;
use super::PageScroll;
use crate::collection::HeartTarget;
use crate::library::track_rows::collect_track_artist_refs;
use crate::menu::MediaTarget;
use crate::navigation::{MixInfo, ViewSelected};
use crate::playback::{PlaybackSource, Player};

const TRACK_RADIO: &str = "TRACK_MIX";

struct MixData {
    tracks: Vec<TidalTrack>,
    mix_type: Option<String>,
    title: Option<String>,
    subtitle: Option<String>,
    image: Option<String>,
}

pub struct MixView {
    mix_id: String,
    info: MixInfo,
    player: Entity<Player>,
    state: LoadState<MixData>,
    scroll: PageScroll,
    header_size: MeasuredSize,
    tracks_size: MeasuredSize,
    focus: TrackFocus,
    _task: Option<Task<()>>,
}

impl EventEmitter<ViewSelected> for MixView {}

impl MixView {
    pub fn new(
        mix_id: String,
        info: Option<MixInfo>,
        player: Entity<Player>,
        scroll: PageScroll,
        cx: &mut Context<Self>,
    ) -> Self {
        let task = Self::request_items(mix_id.clone(), cx);
        Self {
            mix_id,
            info: info.unwrap_or_default(),
            player,
            state: LoadState::Loading,
            scroll,
            header_size: MeasuredSize::default(),
            tracks_size: MeasuredSize::default(),
            focus: TrackFocus::default(),
            _task: Some(task),
        }
    }

    pub fn with_track_focus(mut self, track_id: Option<u64>) -> Self {
        self.focus = TrackFocus::new(track_id);
        self
    }

    fn request_items(mix_id: String, cx: &mut Context<Self>) -> Task<()> {
        request(
            cx,
            move |client| api::fetch_mix_items(client, mix_id),
            |this, result, cx| this.apply(result, cx),
        )
    }

    fn retry(&mut self, cx: &mut Context<Self>) {
        self.state = LoadState::Loading;
        self._task = Some(Self::request_items(self.mix_id.clone(), cx));
        cx.notify();
    }

    fn apply(&mut self, result: Result<Value, PageError>, cx: &mut Context<Self>) {
        self.state = LoadState::from_result(result.map(|mix| {
            let text = |key: &str| {
                mix.text(key)
                    .filter(|text| !text.is_empty())
                    .map(str::to_string)
            };
            MixData {
                tracks: parse_tracks(mix.list("tracks")),
                mix_type: text("mixType"),
                title: text("title"),
                subtitle: text("subtitle"),
                image: text("image"),
            }
        }));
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

    fn mix_type(&self) -> Option<&str> {
        match &self.state {
            LoadState::Ready(data) => data.mix_type.as_deref().or(self.info.mix_type.as_deref()),
            _ => self.info.mix_type.as_deref(),
        }
    }

    fn is_track_radio(&self) -> bool {
        self.mix_type() == Some(TRACK_RADIO)
    }

    fn fetched_field<'a>(
        &'a self,
        read: impl Fn(&'a MixData) -> Option<&'a String>,
    ) -> Option<&'a str> {
        match &self.state {
            LoadState::Ready(data) => read(data).map(String::as_str),
            _ => None,
        }
    }

    fn resolve_media_target(&self) -> MediaTarget {
        MediaTarget::Mix {
            mix_id: self.mix_id.clone(),
            info: MixInfo {
                title: self.title(),
                subtitle: self.subtitle(),
                image: self.image().map(|url| url.to_string()),
                mix_type: self.mix_type().map(str::to_string),
                ..Default::default()
            },
        }
    }

    fn heart_target(&self) -> HeartTarget {
        let target = self.resolve_media_target();
        HeartTarget {
            kind: FavoriteKind::Mix,
            id: self.mix_id.clone(),
            item: target.favorite_item(),
        }
    }

    fn title(&self) -> String {
        Some(self.info.title.as_str())
            .filter(|title| !title.is_empty())
            .or_else(|| self.fetched_field(|data| data.title.as_ref()))
            .unwrap_or("Mix")
            .to_string()
    }

    fn subtitle(&self) -> Option<String> {
        self.info
            .subtitle
            .as_deref()
            .filter(|text| !text.is_empty())
            .or_else(|| self.fetched_field(|data| data.subtitle.as_ref()))
            .map(str::to_string)
    }

    fn image(&self) -> Option<SharedString> {
        self.info
            .image
            .as_deref()
            .filter(|url| !url.is_empty())
            .or_else(|| self.fetched_field(|data| data.image.as_ref()))
            .map(|url| url.to_string().into())
    }

    fn source_kind(&self) -> &'static str {
        if self.is_track_radio() {
            "radio"
        } else {
            "mix"
        }
    }

    fn play(&mut self, start_id: Option<u64>, is_shuffled: bool, cx: &mut Context<Self>) {
        let LoadState::Ready(data) = &self.state else {
            return;
        };
        let tracks = data.tracks.clone();
        let source = PlaybackSource {
            kind: self.source_kind().into(),
            id: self.mix_id.clone(),
            name: self.title(),
        };
        if is_shuffled {
            play_shuffled(&self.player, tracks, source, cx);
        } else {
            play_tracks(&self.player, tracks, start_id, source, cx);
        }
    }

    fn seed_artist(&self, tracks: &[TidalTrack]) -> Option<ArtistRef> {
        if let Some(id) = self.info.artist_id {
            return Some(ArtistRef {
                id,
                name: self.info.artist_name.clone().unwrap_or_default(),
            });
        }
        collect_track_artist_refs(tracks.first()?)
            .into_iter()
            .next()
    }
}

mod header;
mod sticky_header;
mod view;

#[cfg(test)]
mod tests;
