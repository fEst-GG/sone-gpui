use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;
use tidal_client::tidal_api::TidalTrack;

use super::button::{render_button, render_load_failure, ButtonStyle};
use super::card_row::{CardRow, EDGE_PADDING_PX};
use super::focus::FocusRing;
use super::track_row::{render_track_column, render_track_row};
use super::TvRequest;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_artist_image_url, ImageKind, TidalImage};
use crate::navigation::AppView;
use crate::pages::api;
use crate::pages::artist::data::parse_artist_page;
use crate::pages::loading::{request, LoadState, PageError};
use crate::pages::play::{find_start_index, parse_tracks, play_tracks};
use crate::playback::{PlaybackSource, Player};

const TOP_TRACK_COUNT: usize = 5;
const TRACK_SECTION: &str = "TRACK_LIST";
const PICTURE_SIZE_PX: f32 = 200.;

struct ArtistContent {
    name: SharedString,
    picture: Option<SharedString>,
    top_tracks: Vec<TidalTrack>,
    rows: Vec<CardRow>,
}

pub struct TvArtist {
    artist_id: u64,
    name_hint: SharedString,
    player: Entity<Player>,
    ring: FocusRing,
    scroll: ScrollHandle,
    state: LoadState<ArtistContent>,
    _task: Option<Task<()>>,
    _subscription: Subscription,
}

impl EventEmitter<TvRequest> for TvArtist {}

impl TvArtist {
    pub fn new(
        artist_id: u64,
        name_hint: SharedString,
        player: Entity<Player>,
        ring: FocusRing,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscription = cx.observe(&player, |_, _, cx| cx.notify());
        let mut artist = Self {
            artist_id,
            name_hint,
            player,
            ring,
            scroll: ScrollHandle::new(),
            state: LoadState::Loading,
            _task: None,
            _subscription: subscription,
        };
        artist.load(cx);
        artist
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.state = LoadState::Loading;
        let artist_id = self.artist_id;
        self._task = Some(request(
            cx,
            move |client| api::fetch_artist_page(client, artist_id),
            |this, result, cx| this.apply(result, cx),
        ));
        cx.notify();
    }

    fn apply(&mut self, result: Result<Value, PageError>, cx: &mut Context<Self>) {
        self.state = LoadState::from_result(result.map(|page| {
            let data = parse_artist_page(&page);
            let top_section_index = data
                .sections
                .iter()
                .position(|section| section.section_type == TRACK_SECTION);
            let rows = data
                .sections
                .into_iter()
                .enumerate()
                .filter(|(index, _)| Some(*index) != top_section_index)
                .filter_map(|(_, section)| {
                    CardRow::new(
                        &section.title,
                        Some(&section.section_type),
                        section.items,
                        true,
                        cx,
                    )
                })
                .collect();
            let name = match data.name.is_empty() {
                true => self.name_hint.clone(),
                false => data.name.into(),
            };
            ArtistContent {
                name,
                picture: data
                    .picture
                    .as_deref()
                    .and_then(|id| to_tidal_artist_image_url(id, 750)),
                top_tracks: parse_tracks(&data.top_tracks),
                rows,
            }
        }));
        if let LoadState::Failed(error) = &self.state {
            log::warn!(
                "[tv] artist {} failed to load: {}",
                self.artist_id,
                error.message
            );
        }
        cx.notify();
    }

    fn play(&mut self, start_id: Option<u64>, cx: &mut Context<Self>) {
        let LoadState::Ready(content) = &self.state else {
            return;
        };
        if find_start_index(&content.top_tracks, start_id).is_none() {
            return;
        }
        let source = PlaybackSource {
            kind: "artist".into(),
            id: self.artist_id.to_string(),
            name: content.name.to_string(),
        };
        play_tracks(
            &self.player,
            content.top_tracks.clone(),
            start_id,
            source,
            cx,
        );
        cx.emit(TvRequest::ShowNowPlaying);
    }

    fn render_content(
        &self,
        content: &ArtistContent,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let entity = cx.entity().downgrade();
        let current_id = self.player.read(cx).current_track().map(|track| track.id);
        let has_top_tracks = !content.top_tracks.is_empty();
        let play_button = {
            let entity = entity.clone();
            render_button(
                &self.ring,
                "tv-artist-play",
                Some("icons/play.svg"),
                Some("Play".into()),
                ButtonStyle::Primary,
                theme,
            )
            .group("tv-artist-actions")
            .scroller(&self.scroll)
            .with_default(true)
            .on_press(move |_, cx| {
                entity.update(cx, |artist, cx| artist.play(None, cx)).ok();
            })
        };
        let top_tracks_button = {
            let entity = entity.clone();
            let view = AppView::ArtistTracks {
                artist_id: self.artist_id,
                artist_name: content.name.to_string(),
            };
            render_button(
                &self.ring,
                "tv-artist-tracks",
                None,
                Some("Top tracks".into()),
                ButtonStyle::Plain,
                theme,
            )
            .group("tv-artist-actions")
            .scroller(&self.scroll)
            .with_default(!has_top_tracks)
            .on_press(move |_, cx| {
                entity
                    .update(cx, |_, cx| cx.emit(TvRequest::Open(view.clone())))
                    .ok();
            })
        };
        let top_tracks = content
            .top_tracks
            .iter()
            .take(TOP_TRACK_COUNT)
            .enumerate()
            .map(|(index, track)| {
                let entity = entity.clone();
                let track_id = track.id;
                render_track_row(
                    &self.ring,
                    format!("tv-artist-track-{index}"),
                    index + 1,
                    track,
                    Some(track_id) == current_id,
                    theme,
                )
                .scroller(&self.scroll)
                .on_press(move |_, cx| {
                    entity
                        .update(cx, |artist, cx| artist.play(Some(track_id), cx))
                        .ok();
                })
            });
        let rows = content.rows.iter().enumerate().map(|(row_index, row)| {
            let entity = entity.clone();
            let on_press = Rc::new(move |index, cx: &mut App| {
                entity
                    .update(cx, |artist, cx| {
                        if let LoadState::Ready(content) = &artist.state {
                            if let Some(row) = content.rows.get(row_index) {
                                row.activate(index, &artist.player, cx);
                            }
                        }
                    })
                    .ok();
            });
            row.render(
                &self.ring,
                &format!("tv-artist-{row_index}"),
                &self.scroll,
                false,
                on_press,
                theme,
            )
        });
        div()
            .flex()
            .flex_col()
            .gap(px(40.))
            .child(
                div()
                    .px(px(EDGE_PADDING_PX))
                    .flex()
                    .items_center()
                    .gap_8()
                    .child(div().size(px(PICTURE_SIZE_PX)).flex_shrink_0().child(
                        TidalImage::new(content.picture.clone(), ImageKind::Artist).circle(),
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .child(
                                div()
                                    .debug_selector(|| "tv-artist-name".into())
                                    .text_size(px(48.))
                                    .font_weight(TypeRole::DisplaySmall.emphasized_weight())
                                    .child(content.name.clone()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_4()
                                    .when(has_top_tracks, |this| this.child(play_button))
                                    .child(top_tracks_button),
                            ),
                    ),
            )
            .child(render_track_column(top_tracks))
            .children(rows)
    }
}

impl Render for TvArtist {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let entity = cx.entity().downgrade();
        let body = match &self.state {
            LoadState::Loading => div(),
            LoadState::Failed(error) => {
                render_load_failure(&self.ring, &error.message, &theme, move |cx| {
                    entity.update(cx, |artist, cx| artist.load(cx)).ok();
                })
            }
            LoadState::Ready(content) => self.render_content(content, &theme, cx),
        };
        div()
            .id("tv-artist")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .py(px(EDGE_PADDING_PX))
            .child(body)
    }
}
