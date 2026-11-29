pub(crate) mod bio;
mod bio_modal;
pub(crate) mod data;
pub use self::data::format_fans;
mod hero;
mod view;

use gpui_kit::*;
use serde_json::{json, Value};
use tidal_client::tidal_api::{FavoriteKind, TidalTrack};

use self::bio::{parse_bio, strip_bio, BioParagraph};
use self::data::{parse_artist_page, ArtistData};
use self::hero::{hero_sources, resolve_hero_image, HeroSource};
use super::card_row::{CardRow, RowSpec};
use super::loading::{request, LoadState, PageError};
use super::measure::MeasuredWidth;
use super::play::{parse_tracks, play_shuffled, play_tracks};
use super::{api, PageScroll};
use crate::collection::HeartTarget;
use crate::navigation::{AppView, MixInfo, ViewSelected};
use crate::playback::{PlaybackSource, Player};

pub(super) enum SectionView {
    Tracks {
        title: String,
        has_view_all: bool,
        tracks: Vec<TidalTrack>,
    },
    Cards(Entity<CardRow>),
}

pub(super) struct ArtistContent {
    pub data: ArtistData,
    pub top_tracks: Vec<TidalTrack>,
    pub sections: Vec<SectionView>,
    pub bio: Vec<BioParagraph>,
    pub bio_preview: String,
    pub hero_sources: Vec<HeroSource>,
}

pub struct ArtistView {
    artist_id: u64,
    name_hint: String,
    player: Entity<Player>,
    state: LoadState<ArtistContent>,
    hero_index: usize,
    is_bio_open: bool,
    hero_width: MeasuredWidth,
    _scroll: PageScroll,
    _task: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ViewSelected> for ArtistView {}

fn backfill_artist(items: &[Value]) -> Vec<TidalTrack> {
    parse_tracks(items)
        .into_iter()
        .map(|mut track| {
            track.backfill_artist();
            track
        })
        .collect()
}

impl ArtistView {
    pub fn new(
        artist_id: u64,
        name_hint: String,
        player: Entity<Player>,
        scroll: PageScroll,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            artist_id,
            name_hint,
            player,
            state: LoadState::Loading,
            hero_index: 0,
            is_bio_open: false,
            hero_width: MeasuredWidth::default(),
            _scroll: scroll,
            _task: Some(Self::request_page(artist_id, cx)),
            _subscriptions: Vec::new(),
        }
    }

    fn request_page(artist_id: u64, cx: &mut Context<Self>) -> Task<()> {
        request(
            cx,
            move |client| api::fetch_artist_page(client, artist_id),
            |this, result, cx| this.apply(result, cx),
        )
    }

    fn retry(&mut self, cx: &mut Context<Self>) {
        self.state = LoadState::Loading;
        self._task = Some(Self::request_page(self.artist_id, cx));
        cx.notify();
    }

    fn apply(&mut self, result: Result<Value, PageError>, cx: &mut Context<Self>) {
        self.state = match result {
            Err(error) => {
                log::warn!(
                    "[artist] {} failed to load: {}",
                    self.artist_id,
                    error.message
                );
                LoadState::Failed(error)
            }
            Ok(page) => LoadState::Ready(self.read_page(&page, cx)),
        };
        cx.notify();
    }

    fn read_page(&mut self, page: &Value, cx: &mut Context<Self>) -> ArtistContent {
        let data = parse_artist_page(page);
        let mut sections = Vec::new();
        for (index, section) in data.sections.iter().enumerate() {
            if section.items.is_empty() {
                continue;
            }
            match section.section_type.as_str() {
                "TRACK_LIST" => sections.push(SectionView::Tracks {
                    title: section.title.clone(),
                    has_view_all: section.api_path.is_some(),
                    tracks: backfill_artist(&section.items),
                }),
                "ALBUM_LIST" | "ARTIST_LIST" | "PLAYLIST_LIST" | "MIX_LIST" | "VIDEO_LIST" => {
                    let spec = RowSpec {
                        title: section.title.clone(),
                        header: None,
                        section_type: Some(section.section_type.clone()),
                        items: section.items.clone(),
                        view_all: section.api_path.clone().map(|api_path| AppView::ViewAll {
                            title: section.title.clone(),
                            api_path,
                            artist_id: Some(self.artist_id),
                        }),
                        artist_id: Some(self.artist_id),
                        is_inset: true,
                        has_play_buttons: true,
                    };
                    let player = self.player.clone();
                    let row =
                        cx.new(|_| CardRow::new(format!("artist-section-{index}"), spec, player));
                    self._subscriptions.push(
                        cx.subscribe(&row, |_, _, event: &ViewSelected, cx| {
                            cx.emit(ViewSelected(event.0.clone()))
                        }),
                    );
                    sections.push(SectionView::Cards(row));
                }
                _ => {}
            }
        }
        let top_tracks = backfill_artist(&data.top_tracks);
        let first_cover = top_tracks
            .first()
            .and_then(|track| track.album.as_ref())
            .and_then(|album| album.cover.as_deref());
        let sources = hero_sources(
            data.picture.as_deref(),
            data.artwork_id.as_deref(),
            data.album_cover_fallback.as_deref(),
            first_cover,
        );
        let bio = data.bio.as_deref().map(parse_bio).unwrap_or_default();
        let bio_preview = data.bio.as_deref().map(strip_bio).unwrap_or_default();
        ArtistContent {
            top_tracks,
            sections,
            bio,
            bio_preview,
            hero_sources: sources,
            data,
        }
    }

    fn follow_target(&self, data: &ArtistData) -> HeartTarget {
        HeartTarget {
            kind: FavoriteKind::Artist,
            id: self.artist_id.to_string(),
            item: Some(json!({
                "id": self.artist_id,
                "name": self.display_name(),
                "picture": data.picture,
                "artworkId": data.artwork_id,
                "selectedAlbumCoverFallback": data.album_cover_fallback,
            })),
        }
    }

    fn display_name(&self) -> String {
        match &self.state {
            LoadState::Ready(content) if !content.data.name.is_empty() => content.data.name.clone(),
            _ => Some(self.name_hint.clone())
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| "Artist".to_string()),
        }
    }

    fn source(&self) -> PlaybackSource {
        PlaybackSource {
            kind: "artist".into(),
            id: self.artist_id.to_string(),
            name: self.display_name(),
        }
    }

    fn play_top_tracks(&mut self, is_shuffled: bool, cx: &mut Context<Self>) {
        let LoadState::Ready(content) = &self.state else {
            return;
        };
        let tracks = content.top_tracks.clone();
        if is_shuffled {
            play_shuffled(&self.player, tracks, self.source(), cx);
        } else {
            play_tracks(&self.player, tracks, None, self.source(), cx);
        }
    }

    fn play_section_track(&mut self, section: usize, track_id: u64, cx: &mut Context<Self>) {
        let LoadState::Ready(content) = &self.state else {
            return;
        };
        let Some(SectionView::Tracks { tracks, .. }) = content.sections.get(section) else {
            return;
        };
        play_tracks(
            &self.player,
            tracks.clone(),
            Some(track_id),
            self.source(),
            cx,
        );
    }

    fn open_radio(&mut self, cx: &mut Context<Self>) {
        let LoadState::Ready(content) = &self.state else {
            return;
        };
        let Some(mix_id) = content.data.radio_mix_id.clone() else {
            return;
        };
        let name = self.display_name();
        let image = content.data.picture.as_deref().and_then(|id| {
            crate::artwork::to_tidal_artist_image_url(id, 320).map(|url| url.to_string())
        });
        cx.emit(ViewSelected(AppView::Mix {
            mix_id,
            info: Some(MixInfo {
                title: format!("{name} Radio"),
                image,
                mix_type: Some("ARTIST_MIX".into()),
                ..Default::default()
            }),
        }));
    }

    fn current_hero_source(&self, content: &ArtistContent) -> Option<HeroSource> {
        content.hero_sources.get(self.hero_index).cloned()
    }

    fn advance_failed_hero(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<hero::HeroImage> {
        let LoadState::Ready(content) = &self.state else {
            return None;
        };
        let source = self.current_hero_source(content)?;
        let hero_image = resolve_hero_image(&source, window, cx);
        if hero_image.has_failed && self.hero_index + 1 < content.hero_sources.len() {
            self.hero_index += 1;
            window.request_animation_frame();
        }
        Some(hero_image)
    }
}

#[cfg(test)]
mod tests;
