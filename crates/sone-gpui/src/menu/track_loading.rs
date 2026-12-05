use gpui_kit::*;
use sone_core::ErrorKind;
use tidal_client::tidal_api::TidalTrack;

use super::picker::PickerPurpose;
use super::target::{read_radio_id, truncate_label, MediaTarget};
use super::{MenuAction, MenuHost};
use crate::backend::AppState;
use crate::collection::show_failure;
use crate::navigation::{AppView, MixInfo, ViewSelected};
use crate::playback::{is_video, PlaybackSource};
use crate::toast::{ToastKind, Toaster};

impl MenuHost {
    pub(super) fn set_busy(&mut self, action: Option<MenuAction>, cx: &mut Context<Self>) {
        if let Some(layer) = self.menu.as_mut() {
            layer.busy_action = action;
            cx.notify();
        }
    }

    fn keep_load_task(&mut self, load_task: Task<()>) {
        if let Some(layer) = self.menu.as_mut() {
            layer._load_task = Some(load_task);
        }
    }

    pub(super) fn open_radio(
        &mut self,
        track: TidalTrack,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(mix_id) = read_radio_id(track.mixes.as_ref()) {
            self.show_radio(mix_id, &track, window, cx);
            return;
        }
        self.set_busy(Some(MenuAction::GoToRadio), cx);
        let state = AppState::global(cx);
        let client = state.tidal_client.clone();
        let track_id = track.id;
        let detail = state.spawn(async move { client.get_track(track_id).await });
        let load_task = cx.spawn_in(window, async move |this, cx| {
            let detail = detail.await;
            this.update_in(cx, |this, window, cx| {
                let mix_id = detail
                    .ok()
                    .and_then(Result::ok)
                    .and_then(|detail| read_radio_id(detail.get("mixes")));
                match mix_id {
                    Some(mix_id) => this.show_radio(mix_id, &track, window, cx),
                    None => {
                        Toaster::show("Track radio unavailable", ToastKind::Info, cx);
                        this.close(window, cx);
                    }
                }
            })
            .ok();
        });
        self.keep_load_task(load_task);
    }

    fn show_radio(
        &mut self,
        mix_id: String,
        track: &TidalTrack,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let artist = track.artist.as_ref();
        let info = MixInfo {
            title: format!("{} Radio", track.title),
            image: track.album.as_ref().and_then(|album| album.cover.clone()),
            subtitle: Some(format!(
                "Based on {}",
                artist
                    .map(|artist| artist.name.as_str())
                    .unwrap_or_default()
            )),
            mix_type: Some("TRACK_MIX".into()),
            artist_id: artist.map(|artist| artist.id),
            artist_name: artist.map(|artist| artist.name.clone()),
            artist_picture: artist.and_then(|artist| artist.picture.clone()),
        };
        cx.emit(ViewSelected(AppView::Mix {
            mix_id,
            info: Some(info),
        }));
        self.close(window, cx);
    }

    pub(super) fn load_media_tracks(
        &mut self,
        action: MenuAction,
        target: MediaTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_busy(Some(action), cx);
        let state = AppState::global(cx);
        let client = state.tidal_client.clone();
        let request = state.spawn(target.clone().load_tracks(client));
        let load_task = cx.spawn_in(window, async move |this, cx| {
            let tracks = request.await.and_then(|result| result);
            this.update_in(cx, |this, window, cx| {
                this.set_busy(None, cx);
                match tracks {
                    Ok(tracks) => this.use_media_tracks(action, &target, tracks, window, cx),
                    Err(message) => {
                        log::warn!("[menu] tracks failed to load: {message}");
                        show_failure(ErrorKind::Internal, "Failed to load tracks", cx);
                        this.close(window, cx);
                    }
                }
            })
            .ok();
        });
        self.keep_load_task(load_task);
    }

    fn use_media_tracks(
        &mut self,
        action: MenuAction,
        target: &MediaTarget,
        tracks: Vec<TidalTrack>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let label = truncate_label(target.title());
        match action {
            MenuAction::AddToPlaylist => {
                let track_ids = tracks.iter().map(|track| track.id).collect();
                self.show_panel(action, PickerPurpose::AddTracks(track_ids), window, cx);
            }
            _ if tracks.is_empty() => self.close(window, cx),
            MenuAction::PlayNext => {
                self.player
                    .update(cx, |player, cx| player.insert_next(tracks, cx));
                self.finish(format!("\"{label}\" will play next"), window, cx);
            }
            MenuAction::AddToQueue => {
                self.player
                    .update(cx, |player, cx| player.add_to_queue(tracks, cx));
                self.finish(format!("Added \"{label}\" to queue"), window, cx);
            }
            _ => {
                let Some(index) = tracks.iter().position(|track| !is_video(track)) else {
                    show_failure(ErrorKind::Internal, "Failed to play", cx);
                    self.close(window, cx);
                    return;
                };
                let source = PlaybackSource {
                    kind: target.source_kind().into(),
                    id: target.source_id(),
                    name: target.title().to_string(),
                };
                self.player.update(cx, |player, cx| {
                    player.play_queue(tracks, index, source, cx)
                });
                self.finish(format!("Now playing \"{label}\""), window, cx);
            }
        }
    }
}
