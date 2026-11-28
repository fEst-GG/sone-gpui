use gpui_kit::App;

use crate::collection::Library;
use crate::navigation::{AppView, MixInfo, PlaylistSummary};
use crate::pages::CurrentUser;
use crate::playback::PlaybackSource;

pub fn resolve_source_view(
    source: &PlaybackSource,
    focus_track_id: Option<u64>,
    cx: &App,
) -> Option<AppView> {
    let view = resolve_page(source, cx)?;
    Some(match focus_track_id {
        Some(track_id) => view.with_track_focus(track_id),
        None => view,
    })
}

fn resolve_page(source: &PlaybackSource, cx: &App) -> Option<AppView> {
    let name = source.name.clone();
    match source.kind.as_str() {
        "album" => Some(AppView::Album {
            album_id: source.id.parse().ok()?,
            title: name,
        }),
        "playlist" | "playlist-recs" => {
            let user_id = cx.try_global::<CurrentUser>().and_then(|user| user.0);
            let is_user_playlist = Library::global(cx)
                .read(cx)
                .list_own_playlists(user_id)
                .iter()
                .any(|own| own.uuid == source.id);
            Some(AppView::Playlist {
                playlist: PlaylistSummary {
                    uuid: source.id.clone(),
                    title: name,
                    ..Default::default()
                },
                is_user_playlist,
            })
        }
        "mix" => Some(AppView::Mix {
            mix_id: source.id.clone(),
            info: Some(MixInfo {
                title: name,
                ..Default::default()
            }),
        }),
        "radio" => Some(AppView::Mix {
            mix_id: source.id.clone(),
            info: Some(MixInfo {
                title: name,
                mix_type: Some("TRACK_MIX".into()),
                ..Default::default()
            }),
        }),
        "artist" => Some(AppView::Artist {
            artist_id: source.id.parse().ok()?,
            name,
        }),
        "artist-tracks" => Some(AppView::ArtistTracks {
            artist_id: source.id.parse().ok()?,
            artist_name: name,
        }),
        "favorites" => Some(AppView::Favorites),
        _ => None,
    }
}
