use gpui_kit::SharedString;

use crate::artwork::ImageKind;
use crate::menu::{MediaTarget, MenuTarget};
use crate::navigation::library_items::is_own_playlist;
use crate::navigation::{AppView, LibraryFilter, MixInfo, PlaylistFolder, PlaylistSummary};
use crate::pages::play::MediaTarget as PlayTarget;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum EntryTarget {
    Loved,
    Playlist(PlaylistSummary),
    Folder(PlaylistFolder),
    Album { album_id: u64, title: String },
    Artist { artist_id: u64, name: String },
    Mix { mix_id: String, info: MixInfo },
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct LibraryEntry {
    pub key: String,
    pub target: EntryTarget,
    pub title: String,
    pub subtitle: String,
    pub image: Option<SharedString>,
    pub image_kind: ImageKind,
    pub added_at: String,
    pub creator: String,
    pub is_own: bool,
    pub is_downloaded: bool,
    pub is_pinned: bool,
}

pub(super) fn view_key(view: &AppView) -> Option<String> {
    match view {
        AppView::Playlist { playlist, .. } => Some(format!("playlist-{}", playlist.uuid)),
        AppView::PlaylistFolder(folder) => Some(format!("folder-{}", folder.id)),
        AppView::Album { album_id, .. } => Some(format!("album-{album_id}")),
        AppView::Artist { artist_id, .. } => Some(format!("artist-{artist_id}")),
        AppView::Mix { mix_id, .. } => Some(format!("mix-{mix_id}")),
        _ => None,
    }
}

impl LibraryEntry {
    pub fn added_date(&self) -> &str {
        self.added_at.get(..10).unwrap_or_default()
    }

    pub fn view(&self, user_id: Option<u64>) -> AppView {
        match &self.target {
            EntryTarget::Loved => AppView::Favorites,
            EntryTarget::Playlist(playlist) => AppView::Playlist {
                playlist: playlist.clone(),
                is_user_playlist: is_own_playlist(playlist, user_id),
            },
            EntryTarget::Folder(folder) => AppView::PlaylistFolder(folder.clone()),
            EntryTarget::Album { album_id, title } => AppView::Album {
                album_id: *album_id,
                title: title.clone(),
            },
            EntryTarget::Artist { artist_id, name } => AppView::Artist {
                artist_id: *artist_id,
                name: name.clone(),
            },
            EntryTarget::Mix { mix_id, info } => AppView::Mix {
                mix_id: mix_id.clone(),
                info: Some(info.clone()),
            },
        }
    }

    pub fn menu_target(&self, user_id: Option<u64>) -> Option<MenuTarget> {
        let media = match &self.target {
            EntryTarget::Loved => return None,
            EntryTarget::Folder(folder) => return Some(MenuTarget::Folder(folder.clone())),
            EntryTarget::Playlist(playlist) => MediaTarget::Playlist {
                playlist: playlist.clone(),
                is_user_playlist: is_own_playlist(playlist, user_id),
            },
            EntryTarget::Album { album_id, title } => MediaTarget::Album {
                album_id: *album_id,
                title: title.clone(),
            },
            EntryTarget::Artist { artist_id, name } => MediaTarget::Artist {
                artist_id: *artist_id,
                name: name.clone(),
            },
            EntryTarget::Mix { mix_id, info } => MediaTarget::Mix {
                mix_id: mix_id.clone(),
                info: info.clone(),
            },
        };
        Some(MenuTarget::Media(media))
    }

    pub fn play_target(&self) -> Option<(PlayTarget, String)> {
        let target = match &self.target {
            EntryTarget::Loved => PlayTarget::LovedTracks,
            EntryTarget::Folder(_) => return None,
            EntryTarget::Playlist(playlist) => PlayTarget::Playlist(playlist.uuid.clone()),
            EntryTarget::Album { album_id, .. } => PlayTarget::Album(*album_id),
            EntryTarget::Artist { artist_id, .. } => PlayTarget::Artist(*artist_id),
            EntryTarget::Mix { mix_id, .. } => PlayTarget::Mix(mix_id.clone()),
        };
        Some((target, self.title.clone()))
    }

    pub fn is_of_kind(&self, kind: LibraryFilter) -> bool {
        let own_kind = match &self.target {
            EntryTarget::Loved | EntryTarget::Playlist(_) | EntryTarget::Folder(_) => {
                LibraryFilter::Playlists
            }
            EntryTarget::Album { .. } => LibraryFilter::Albums,
            EntryTarget::Artist { .. } => LibraryFilter::Artists,
            EntryTarget::Mix { .. } => LibraryFilter::Mixes,
        };
        own_kind == kind
    }

    pub fn is_active(&self, current: &AppView) -> bool {
        match (&self.target, current) {
            (EntryTarget::Loved, AppView::Favorites) => true,
            (
                EntryTarget::Playlist(playlist),
                AppView::Playlist {
                    playlist: shown, ..
                },
            ) => playlist.uuid == shown.uuid,
            (EntryTarget::Folder(folder), AppView::PlaylistFolder(shown)) => folder.id == shown.id,
            (
                EntryTarget::Album { album_id, .. },
                AppView::Album {
                    album_id: shown, ..
                },
            ) => album_id == shown,
            (
                EntryTarget::Artist { artist_id, .. },
                AppView::Artist {
                    artist_id: shown, ..
                },
            ) => artist_id == shown,
            (EntryTarget::Mix { mix_id, .. }, AppView::Mix { mix_id: shown, .. }) => {
                mix_id == shown
            }
            _ => false,
        }
    }
}
