use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use super::Layout;
use crate::backend::AppState;
use crate::collection::Library;
use crate::deep_link::DeepLink;
use crate::navigation::{is_own_playlist, AppView, PlaylistSummary};
use crate::pages::CurrentUser;

impl Layout {
    pub(crate) fn open_deep_link(&mut self, url: &str, cx: &mut Context<Self>) {
        let Some(link) = DeepLink::parse(url) else {
            log::warn!("[deep-link] ignored {url}");
            return;
        };
        match link {
            DeepLink::Album(album_id) => self.navigate(
                AppView::Album {
                    album_id,
                    title: String::new(),
                },
                cx,
            ),
            DeepLink::Artist(artist_id) => self.navigate(
                AppView::Artist {
                    artist_id,
                    name: String::new(),
                },
                cx,
            ),
            DeepLink::Mix(mix_id) => self.navigate(AppView::Mix { mix_id, info: None }, cx),
            DeepLink::Playlist(uuid) => {
                let view = build_playlist_view(uuid, cx);
                self.navigate(view, cx)
            }
            DeepLink::Track(track_id) => self.play_linked_track(track_id, cx),
        }
    }

    fn play_linked_track(&mut self, track_id: u64, cx: &mut Context<Self>) {
        let client = AppState::global(cx).tidal_client.clone();
        let fetch = AppState::global(cx).spawn(async move { client.get_track(track_id).await });
        let player = self.player.clone();
        cx.spawn(async move |_, cx| {
            let track = match fetch.await {
                Ok(Ok(value)) => {
                    serde_json::from_value::<TidalTrack>(value).map_err(|e| e.to_string())
                }
                Ok(Err(error)) => Err(error.to_string()),
                Err(message) => Err(message),
            };
            match track {
                Ok(track) => {
                    player.update(cx, |player, cx| player.play_track(track, cx));
                }
                Err(message) => {
                    log::warn!("[deep-link] the track {track_id} was not played: {message}")
                }
            }
        })
        .detach();
    }
}

fn build_playlist_view(uuid: String, cx: &App) -> AppView {
    let stored_playlist = Library::global(cx)
        .read(cx)
        .collection()
        .store()
        .playlist(&uuid)
        .ok()
        .flatten();
    let Some(stored_playlist) = stored_playlist else {
        return AppView::Playlist {
            playlist: PlaylistSummary {
                uuid,
                ..Default::default()
            },
            is_user_playlist: false,
        };
    };
    let playlist = PlaylistSummary::from(&stored_playlist);
    let user_id = cx.try_global::<CurrentUser>().and_then(|user| user.0);
    AppView::Playlist {
        is_user_playlist: is_own_playlist(&playlist, user_id),
        playlist,
    }
}
