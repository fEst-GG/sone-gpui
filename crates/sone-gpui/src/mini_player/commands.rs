use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use super::MiniPlayer;
use crate::menu::MenuHost;
use crate::navigation::{AppView, MixInfo, PlaylistSummary, ViewSelected};
use crate::playback::PlaybackSource;
use crate::share::{copy_share_link, ShareTarget};

const NAVIGABLE_SOURCES: [&str; 9] = [
    "album",
    "playlist",
    "playlist-recs",
    "mix",
    "artist",
    "artist-tracks",
    "favorites",
    "radio",
    "save-for-later",
];

pub fn is_navigable(source: &PlaybackSource) -> bool {
    NAVIGABLE_SOURCES.contains(&source.kind.as_str())
}

pub fn leave_mini_player(cx: &mut App) -> bool {
    let Some(mini) = MiniPlayer::try_global(cx).filter(|mini| mini.read(cx).is_open()) else {
        return false;
    };
    mini.update(cx, |mini, cx| mini.close(cx));
    cx.activate(true);
    true
}

fn show_view(view: AppView, cx: &mut App) {
    if leave_mini_player(cx) {
        MenuHost::global(cx).update(cx, |_, cx| cx.emit(ViewSelected(view)));
    }
}

pub fn show_album(track: &TidalTrack, cx: &mut App) {
    let Some(album) = track.album.as_ref() else {
        return;
    };
    show_view(
        AppView::Album {
            album_id: album.id,
            title: album.title.clone(),
        },
        cx,
    );
}

pub fn show_artist(track: &TidalTrack, cx: &mut App) {
    let Some(artist) = track.artist.as_ref() else {
        return;
    };
    show_view(
        AppView::Artist {
            artist_id: artist.id,
            name: artist.name.clone(),
        },
        cx,
    );
}

pub fn resolve_source_view(source: &PlaybackSource) -> Option<AppView> {
    let name = source.name.clone();
    let mix = |mix_type: Option<&str>| AppView::Mix {
        mix_id: source.id.clone(),
        info: Some(MixInfo {
            title: name.clone(),
            mix_type: mix_type.map(str::to_string),
            ..Default::default()
        }),
    };
    match source.kind.as_str() {
        "favorites" => Some(AppView::Favorites),
        "save-for-later" => Some(AppView::SaveForLater),
        "album" => Some(AppView::Album {
            album_id: source.id.parse().ok()?,
            title: name,
        }),
        "playlist" | "playlist-recs" => Some(AppView::Playlist {
            playlist: PlaylistSummary {
                uuid: source.id.clone(),
                title: match source.kind.as_str() {
                    "playlist" => name,
                    _ => String::new(),
                },
                ..Default::default()
            },
            is_user_playlist: false,
        }),
        "mix" => Some(mix(None)),
        "radio" => Some(mix(Some("TRACK_MIX"))),
        "artist" => Some(AppView::Artist {
            artist_id: source.id.parse().ok()?,
            name,
        }),
        "artist-tracks" => Some(AppView::ArtistTracks {
            artist_id: source.id.parse().ok()?,
            artist_name: name,
        }),
        _ => None,
    }
}

pub fn show_source(source: &PlaybackSource, track_id: u64, cx: &mut App) {
    if let Some(view) = resolve_source_view(source) {
        show_view(view.with_track_focus(track_id), cx);
    }
}

pub fn share_track(track: &TidalTrack, cx: &mut App) {
    copy_share_link(ShareTarget::Track(track.id), cx);
}

#[cfg(test)]
mod tests {
    use super::{is_navigable, resolve_source_view};
    use crate::navigation::AppView;
    use crate::playback::PlaybackSource;

    fn source(kind: &str, id: &str) -> PlaybackSource {
        PlaybackSource {
            kind: kind.into(),
            id: id.into(),
            name: "Name".into(),
        }
    }

    #[test]
    fn the_navigable_kinds_are_the_ones_of_the_web_app() {
        for kind in [
            "album",
            "playlist",
            "playlist-recs",
            "mix",
            "artist",
            "artist-tracks",
            "favorites",
            "radio",
            "save-for-later",
        ] {
            assert!(is_navigable(&source(kind, "1")), "{kind}");
        }
        assert!(!is_navigable(&source("search", "1")));
        assert!(resolve_source_view(&source("search", "1")).is_none());
    }

    #[test]
    fn a_source_opens_its_own_page() {
        assert_eq!(
            resolve_source_view(&source("album", "7")),
            Some(AppView::Album {
                album_id: 7,
                title: "Name".into()
            })
        );
        assert_eq!(
            resolve_source_view(&source("favorites", "x")),
            Some(AppView::Favorites)
        );
        assert_eq!(
            resolve_source_view(&source("save-for-later", "save-for-later")),
            Some(AppView::SaveForLater)
        );
        assert!(resolve_source_view(&source("album", "x")).is_none());
        assert!(matches!(
            resolve_source_view(&source("radio", "5")),
            Some(AppView::Mix { mix_id, info: Some(info) })
                if mix_id == "5" && info.mix_type.as_deref() == Some("TRACK_MIX")
        ));
        assert!(matches!(
            resolve_source_view(&source("playlist-recs", "u")),
            Some(AppView::Playlist { playlist, .. }) if playlist.uuid == "u" && playlist.title.is_empty()
        ));
    }
}
