use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use super::button::{render_button, render_load_failure, ButtonStyle};
use super::card_row::{BottomDetector, EDGE_PADDING_PX};
use super::focus::FocusRing;
use super::track_row::{render_track_column, render_track_row};
use super::TvRequest;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::collection::Library;
use crate::library::{build_loved_source, track_cover_id};
use crate::navigation::{AppView, PlaylistSummary};
use crate::pages::loading::LoadState;
use crate::pages::play::{find_start_index, play_shuffled, play_tracks, MediaTarget};
use crate::playback::{PlaybackSource, Player};

mod edit;
mod load;

const COVER_SIZE_PX: f32 = 240.;

pub fn resolve_track_target(view: &AppView) -> Option<MediaTarget> {
    Some(match view {
        AppView::Album { album_id, .. } => MediaTarget::Album(*album_id),
        AppView::Playlist { playlist, .. } => MediaTarget::Playlist(playlist.uuid.clone()),
        AppView::Mix { mix_id, .. } => MediaTarget::Mix(mix_id.clone()),
        AppView::ArtistTracks { artist_id, .. } => MediaTarget::Artist(*artist_id),
        AppView::Favorites => MediaTarget::LovedTracks,
        _ => return None,
    })
}

pub struct TvTrackList {
    target: MediaTarget,
    title: SharedString,
    player: Entity<Player>,
    ring: FocusRing,
    scroll: ScrollHandle,
    state: LoadState<Vec<TidalTrack>>,
    next_offset: Option<u32>,
    own_playlist: Option<PlaylistSummary>,
    bottom_detector: BottomDetector,
    _task: Option<Task<()>>,
    _more_task: Option<Task<()>>,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<TvRequest> for TvTrackList {}

impl TvTrackList {
    pub fn new(
        target: MediaTarget,
        title: SharedString,
        player: Entity<Player>,
        ring: FocusRing,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = [
            cx.observe(&player, |_, _, cx| cx.notify()),
            cx.observe(&Library::global(cx), |list, _, cx| {
                list.refresh_own_playlist(cx)
            }),
        ];
        let mut list = Self {
            target,
            title,
            player,
            ring,
            scroll: ScrollHandle::new(),
            state: LoadState::Loading,
            next_offset: None,
            own_playlist: None,
            bottom_detector: BottomDetector::default(),
            _task: None,
            _more_task: None,
            _subscriptions: subscriptions,
        };
        list.refresh_own_playlist(cx);
        list.load(cx);
        list
    }

    fn build_source(&self) -> PlaybackSource {
        let (kind, id) = match &self.target {
            MediaTarget::LovedTracks => return build_loved_source(),
            MediaTarget::Album(id) => ("album", id.to_string()),
            MediaTarget::Playlist(uuid) => ("playlist", uuid.clone()),
            MediaTarget::Mix(id) => ("mix", id.clone()),
            MediaTarget::Artist(id) => ("artist", id.to_string()),
        };
        PlaybackSource {
            kind: kind.into(),
            id,
            name: self.title.to_string(),
        }
    }

    fn play(&mut self, start_id: Option<u64>, is_shuffled: bool, cx: &mut Context<Self>) {
        let LoadState::Ready(tracks) = &self.state else {
            return;
        };
        if find_start_index(tracks, start_id).is_none() {
            return;
        }
        let source = self.build_source();
        match is_shuffled {
            true => play_shuffled(&self.player, tracks.clone(), source, cx),
            false => play_tracks(&self.player, tracks.clone(), start_id, source, cx),
        }
        cx.emit(TvRequest::ShowNowPlaying);
    }

    fn render_header(
        &self,
        tracks: &[TidalTrack],
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let cover_url = tracks
            .first()
            .and_then(track_cover_id)
            .and_then(|id| to_tidal_image_url(id, 640));
        let own_playlist = self.own_playlist.clone();
        let title: SharedString = match &own_playlist {
            Some(playlist) => playlist.title.clone().into(),
            None => self.title.clone(),
        };
        let edit_buttons = own_playlist.map(|playlist| self.render_edit_buttons(playlist, theme));
        let build_button = |id: &'static str, icon, label: &'static str, style, is_shuffled| {
            let entity = cx.entity().downgrade();
            render_button(&self.ring, id, Some(icon), Some(label.into()), style, theme)
                .group("tv-track-actions")
                .scroller(&self.scroll)
                .with_default(id == "tv-list-play")
                .on_press(move |_, cx| {
                    entity
                        .update(cx, |list, cx| list.play(None, is_shuffled, cx))
                        .ok();
                })
        };
        div()
            .px(px(EDGE_PADDING_PX))
            .flex()
            .items_end()
            .gap_8()
            .child(
                div()
                    .size(px(COVER_SIZE_PX))
                    .flex_shrink_0()
                    .rounded(px(12.))
                    .overflow_hidden()
                    .bg(theme.bg_surface_hover)
                    .child(TidalImage::new(cover_url, ImageKind::Album).rounded(px(12.))),
            )
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        div()
                            .debug_selector(|| "tv-list-title".into())
                            .text_size(px(44.))
                            .font_weight(TypeRole::DisplaySmall.emphasized_weight())
                            .truncate()
                            .child(title),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_4()
                            .when(!tracks.is_empty(), |this| {
                                this.child(build_button(
                                    "tv-list-play",
                                    "icons/play.svg",
                                    "Play",
                                    ButtonStyle::Primary,
                                    false,
                                ))
                                .child(build_button(
                                    "tv-list-shuffle",
                                    "icons/shuffle.svg",
                                    "Shuffle",
                                    ButtonStyle::Plain,
                                    true,
                                ))
                            })
                            .children(edit_buttons.into_iter().flatten()),
                    ),
            )
    }
}

impl Render for TvTrackList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.next_offset.is_some() && self.bottom_detector.is_reached(&self.scroll, cx) {
            cx.defer_in(window, |list, _, cx| list.load_more(cx));
        }
        let theme = *DerivedTheme::global(cx);
        let entity = cx.entity().downgrade();
        let current_id = self.player.read(cx).current_track().map(|track| track.id);
        let body = match &self.state {
            LoadState::Loading => div(),
            LoadState::Failed(error) => {
                render_load_failure(&self.ring, &error.message, &theme, move |cx| {
                    entity.update(cx, |list, cx| list.load(cx)).ok();
                })
            }
            LoadState::Ready(tracks) => {
                let rows = tracks.iter().enumerate().map(|(index, track)| {
                    let entity = entity.clone();
                    let track_id = track.id;
                    render_track_row(
                        &self.ring,
                        format!("tv-track-{index}"),
                        index + 1,
                        track,
                        Some(track.id) == current_id,
                        &theme,
                    )
                    .scroller(&self.scroll)
                    .on_press(move |_, cx| {
                        entity
                            .update(cx, |list, cx| list.play(Some(track_id), false, cx))
                            .ok();
                    })
                });
                div()
                    .flex()
                    .flex_col()
                    .gap_8()
                    .child(self.render_header(tracks, &theme, cx))
                    .when(tracks.is_empty(), |this| {
                        this.child(
                            div()
                                .debug_selector(|| "tv-list-empty".into())
                                .px(px(EDGE_PADDING_PX))
                                .text_size(px(22.))
                                .text_color(theme.text_muted)
                                .child("Nothing to show here yet"),
                        )
                    })
                    .child(render_track_column(rows))
            }
        };
        div()
            .id("tv-track-list")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .py(px(EDGE_PADDING_PX))
            .child(body)
    }
}
