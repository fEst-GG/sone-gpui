use gpui_kit::*;
use serde_json::Value;
use tidal_client::tidal_api::{FavoriteKind, TidalTrack};

use super::api;
use super::controls::shuffle_tracks;
use super::json::JsonExt;
use super::links::ArtistRef;
use super::loading::{request, LoadState, PageError};
use super::play::{parse_tracks, play_tracks};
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
    _task: Option<Task<()>>,
}

impl EventEmitter<ViewSelected> for MixView {}

impl MixView {
    pub fn new(
        mix_id: String,
        info: Option<MixInfo>,
        player: Entity<Player>,
        cx: &mut Context<Self>,
    ) -> Self {
        let requested_id = mix_id.clone();
        let task = request(
            cx,
            move |client| api::fetch_mix_items(client, requested_id),
            |this, result, cx| this.apply(result, cx),
        );
        Self {
            mix_id,
            info: info.unwrap_or_default(),
            player,
            state: LoadState::Loading,
            _task: Some(task),
        }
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
        cx.notify();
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

    fn source_id(&self) -> String {
        let kind = if self.is_track_radio() {
            "radio"
        } else {
            "mix"
        };
        format!("{kind}:{}", self.mix_id)
    }

    fn play(&mut self, start_id: Option<u64>, is_shuffled: bool, cx: &mut Context<Self>) {
        let LoadState::Ready(data) = &self.state else {
            return;
        };
        let tracks = if is_shuffled {
            shuffle_tracks(data.tracks.clone())
        } else {
            data.tracks.clone()
        };
        let source = PlaybackSource {
            id: self.source_id(),
            name: self.title().into(),
        };
        play_tracks(&self.player, tracks, start_id, source, cx);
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

mod view;

#[cfg(test)]
mod tests;
