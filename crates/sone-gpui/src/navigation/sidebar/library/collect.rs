use serde_json::Value;
use sone_store::{Favorite, FolderEntry, FolderItem, OfflineCollection};
use tidal_client::tidal_api::FavoriteKind;

use super::entry::{EntryTarget, LibraryEntry};
use crate::artwork::{to_tidal_image_url, ImageKind};
use crate::collection::{Library, RecentKind};
use crate::navigation::library_items::{
    format_folder_subtitle, format_playlist_count, is_own_playlist, resolve_creator_name,
};
use crate::navigation::{MixInfo, PlaylistFolder, PlaylistSummary};
use crate::offline::Downloads;

const IMAGE_SIZE: u32 = 160;

fn read_text<'a>(item: &'a Value, path: &str) -> Option<&'a str> {
    item.pointer(path)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
}

fn format_artists(item: &Value) -> String {
    let names: Vec<&str> = item
        .get("artists")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|artist| read_text(artist, "/name"))
        .collect();
    if names.is_empty() {
        return read_text(item, "/artist/name")
            .unwrap_or("Unknown Artist")
            .to_string();
    }
    names.join(", ")
}

fn join_subtitle(kind: &str, detail: Option<String>) -> String {
    match detail.filter(|detail| !detail.is_empty()) {
        Some(detail) => format!("{kind} · {detail}"),
        None => kind.to_string(),
    }
}

impl LibraryEntry {
    pub(super) fn from_loved_tracks(track_count: usize, is_downloaded: bool) -> Self {
        let detail =
            (track_count > 0).then(|| format_playlist_count(Some(track_count as u32), None));
        Self {
            key: "loved-tracks".into(),
            target: EntryTarget::Loved,
            title: "Loved Tracks".into(),
            subtitle: join_subtitle("Playlist", detail),
            image: None,
            image_kind: ImageKind::Playlist,
            added_at: String::new(),
            is_own: true,
            is_downloaded,
        }
    }

    pub(super) fn from_folder_entry(
        entry: &FolderEntry,
        user_id: Option<u64>,
        downloads: &Downloads,
    ) -> Self {
        match &entry.item {
            FolderItem::Folder(folder) => {
                let folder = PlaylistFolder::from(folder);
                Self {
                    key: format!("folder-{}", folder.id),
                    title: folder.name.clone(),
                    subtitle: format_folder_subtitle(folder.total_number_of_items),
                    image: None,
                    image_kind: ImageKind::Folder,
                    added_at: entry.added_at.clone(),
                    is_own: true,
                    is_downloaded: false,
                    target: EntryTarget::Folder(folder),
                }
            }
            FolderItem::Playlist(playlist) => {
                let playlist = PlaylistSummary::from(playlist);
                let is_own = is_own_playlist(&playlist, user_id);
                let owner = match is_own {
                    true => Some("You".to_string()),
                    false => resolve_creator_name(&playlist),
                };
                Self {
                    key: format!("playlist-{}", playlist.uuid),
                    title: playlist.title.clone(),
                    subtitle: join_subtitle("Playlist", owner),
                    image: playlist
                        .image
                        .as_deref()
                        .and_then(|id| to_tidal_image_url(id, IMAGE_SIZE)),
                    image_kind: ImageKind::Playlist,
                    added_at: entry.added_at.clone(),
                    is_own,
                    is_downloaded: downloads
                        .is_enabled(&OfflineCollection::Playlist(playlist.uuid.clone())),
                    target: EntryTarget::Playlist(playlist),
                }
            }
        }
    }

    pub(super) fn from_album(favorite: &Favorite, downloads: &Downloads) -> Option<Self> {
        let item = &favorite.item;
        let album_id = favorite.id.parse().ok()?;
        let title = read_text(item, "/title")?.to_string();
        Some(Self {
            key: format!("album-{album_id}"),
            subtitle: join_subtitle("Album", Some(format_artists(item))),
            image: read_text(item, "/cover").and_then(|id| to_tidal_image_url(id, IMAGE_SIZE)),
            image_kind: ImageKind::Album,
            added_at: favorite.added_at.clone(),
            is_own: false,
            is_downloaded: downloads.is_enabled(&OfflineCollection::Album(album_id)),
            target: EntryTarget::Album {
                album_id,
                title: title.clone(),
            },
            title,
        })
    }

    pub(super) fn from_artist(favorite: &Favorite) -> Option<Self> {
        let item = &favorite.item;
        let artist_id = favorite.id.parse().ok()?;
        let name = read_text(item, "/name")?.to_string();
        let picture =
            read_text(item, "/picture").or_else(|| read_text(item, "/selectedAlbumCoverFallback"));
        Some(Self {
            key: format!("artist-{artist_id}"),
            subtitle: "Artist".into(),
            image: picture.and_then(|id| to_tidal_image_url(id, IMAGE_SIZE)),
            image_kind: ImageKind::Artist,
            added_at: favorite.added_at.clone(),
            is_own: false,
            is_downloaded: false,
            target: EntryTarget::Artist {
                artist_id,
                name: name.clone(),
            },
            title: name,
        })
    }

    pub(super) fn from_mix(favorite: &Favorite) -> Self {
        let item = &favorite.item;
        let read = |path: &str| read_text(item, path).map(str::to_string);
        let info = MixInfo {
            title: read("/title").unwrap_or_default(),
            image: read("/images/MEDIUM/url"),
            subtitle: read("/subTitle"),
            mix_type: read("/mixType"),
            ..MixInfo::default()
        };
        Self {
            key: format!("mix-{}", favorite.id),
            title: info.title.clone(),
            subtitle: join_subtitle("Mix", info.subtitle.clone()),
            image: read("/images/SMALL/url").map(Into::into),
            image_kind: ImageKind::Album,
            added_at: favorite.added_at.clone(),
            is_own: false,
            is_downloaded: false,
            target: EntryTarget::Mix {
                mix_id: favorite.id.clone(),
                info,
            },
        }
    }
}

pub(super) fn collect_entries(
    library: &Library,
    downloads: &Downloads,
    user_id: Option<u64>,
) -> Vec<LibraryEntry> {
    let is_loved_downloaded = downloads.is_enabled(&OfflineCollection::LovedTracks);
    let mut entries = vec![LibraryEntry::from_loved_tracks(
        library.favorite_count(FavoriteKind::Track),
        is_loved_downloaded,
    )];
    entries.extend(
        library
            .root_entries()
            .iter()
            .map(|entry| LibraryEntry::from_folder_entry(entry, user_id, downloads)),
    );
    entries.extend(
        library
            .favorites(FavoriteKind::Album)
            .iter()
            .filter_map(|favorite| LibraryEntry::from_album(favorite, downloads)),
    );
    entries.extend(
        library
            .favorites(FavoriteKind::Artist)
            .iter()
            .filter_map(LibraryEntry::from_artist),
    );
    entries.extend(
        library
            .favorites(FavoriteKind::Mix)
            .iter()
            .map(LibraryEntry::from_mix),
    );
    entries
}

pub(super) fn sort_by_recents(entries: &mut [LibraryEntry], library: &Library) {
    let rank = |entry: &LibraryEntry| {
        let (kind, id) = match &entry.target {
            EntryTarget::Playlist(playlist) => (RecentKind::Playlists, playlist.uuid.as_str()),
            EntryTarget::Folder(folder) => (RecentKind::Folders, folder.id.as_str()),
            _ => return None,
        };
        library
            .recent_ids(kind)
            .iter()
            .position(|recent| recent == id)
    };
    entries.sort_by_cached_key(|entry| match &entry.target {
        EntryTarget::Loved => (0, 0, std::cmp::Reverse(String::new())),
        _ => match rank(entry) {
            Some(rank) => (1, rank, std::cmp::Reverse(String::new())),
            None => (2, 0, std::cmp::Reverse(entry.added_at.clone())),
        },
    });
}
