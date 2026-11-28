mod feed_unseen;
mod history;
mod library_items;
mod library_sort;
mod sidebar;
#[cfg(test)]
pub(crate) use sidebar::tests::store_playlists;
mod sort_dropdown;

use gpui_kit::SharedString;

pub use feed_unseen::FeedUnseen;
pub use history::NavigationHistory;
pub use library_sort::LibrarySort;
pub use sort_dropdown::{SortChanged, SortDropdown};

pub use library_items::{
    format_folder_subtitle, format_playlist_count, is_own_playlist, resolve_creator_name,
    PlaylistFolder, PlaylistSummary,
};
#[cfg(test)]
pub use sidebar::SidebarMode;
pub use sidebar::{render_sidebar, Sidebar};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryFilter {
    Playlists,
    Albums,
    Artists,
    Mixes,
}

impl LibraryFilter {
    pub(crate) const ALL: [LibraryFilter; 4] = [
        LibraryFilter::Playlists,
        LibraryFilter::Albums,
        LibraryFilter::Artists,
        LibraryFilter::Mixes,
    ];

    pub fn label(self) -> &'static str {
        match self {
            LibraryFilter::Playlists => "Playlists",
            LibraryFilter::Albums => "Albums",
            LibraryFilter::Artists => "Artists",
            LibraryFilter::Mixes => "Mixes",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum AppView {
    Home,
    Explore,
    Feed,
    Favorites,
    Library,
    Playlist {
        playlist: PlaylistSummary,
        is_user_playlist: bool,
    },
    PlaylistFolder(PlaylistFolder),
    LibraryViewAll(LibraryFilter),
    Album {
        album_id: u64,
        title: String,
    },
    AlbumTrack {
        album_id: u64,
        title: String,
        track_id: u64,
    },
    Artist {
        artist_id: u64,
        name: String,
    },
    Search {
        query: String,
        tab: Option<SearchTab>,
    },
    ViewAll {
        title: String,
        api_path: String,
        artist_id: Option<u64>,
    },
    Mix {
        mix_id: String,
        info: Option<MixInfo>,
    },
    ExplorePage {
        api_path: String,
        title: String,
    },
    ArtistTracks {
        artist_id: u64,
        artist_name: String,
    },
    Profile,
    NotFound,
    ProfilePlaylists {
        playlists: Vec<ProfilePlaylistSummary>,
        profile_name: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchTab {
    All,
    TopHits,
    Tracks,
    Videos,
    Playlists,
    Albums,
    Artists,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct MixInfo {
    pub title: String,
    pub image: Option<String>,
    pub subtitle: Option<String>,
    pub mix_type: Option<String>,
    pub artist_id: Option<u64>,
    pub artist_name: Option<String>,
    pub artist_picture: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProfilePlaylistSummary {
    pub id: String,
    pub title: String,
    pub access_type: Option<String>,
    pub number_of_tracks: Option<u32>,
    pub cover_url: Option<String>,
}

impl AppView {
    pub fn focus_track(album_id: u64, title: impl Into<String>, track_id: u64) -> Self {
        AppView::AlbumTrack {
            album_id,
            title: title.into(),
            track_id,
        }
    }

    pub fn without_track_focus(self) -> Self {
        match self {
            AppView::AlbumTrack {
                album_id, title, ..
            } => AppView::Album { album_id, title },
            view => view,
        }
    }

    pub fn title(&self) -> SharedString {
        match self {
            AppView::Home => "Home".into(),
            AppView::Explore => "Explore".into(),
            AppView::Feed => "Feed".into(),
            AppView::Favorites => "Loved Tracks".into(),
            AppView::Library => "Your Library".into(),
            AppView::Playlist { playlist, .. } => playlist.title.clone().into(),
            AppView::PlaylistFolder(folder) => folder.name.clone().into(),
            AppView::LibraryViewAll(filter) => filter.label().into(),
            AppView::Album { title, .. } | AppView::AlbumTrack { title, .. } => {
                title.clone().into()
            }
            AppView::Artist { name, .. } => name.clone().into(),
            AppView::Search { query, .. } if query.is_empty() => "Search".into(),
            AppView::Search { query, .. } => format!("Results for \"{query}\"").into(),
            AppView::ViewAll { title, .. } | AppView::ExplorePage { title, .. } => {
                title.clone().into()
            }
            AppView::Mix { info, .. } => info
                .as_ref()
                .map(|info| info.title.clone())
                .unwrap_or_default()
                .into(),
            AppView::ArtistTracks { artist_name, .. } => artist_name.clone().into(),
            AppView::Profile => "Profile".into(),
            AppView::NotFound => "Page not found".into(),
            AppView::ProfilePlaylists { profile_name, .. } => profile_name.clone().into(),
        }
    }
}

pub struct ViewSelected(pub AppView);

pub struct ViewReplaced(pub AppView);
