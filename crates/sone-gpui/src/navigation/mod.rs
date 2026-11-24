mod library_items;
mod sidebar;

use gpui_kit::SharedString;

pub use library_items::{
    format_playlist_count, resolve_creator_name, PlaylistFolder, PlaylistSummary,
};
pub use sidebar::Sidebar;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryFilter {
    Playlists,
    Albums,
    Artists,
    Mixes,
}

impl LibraryFilter {
    const ALL: [LibraryFilter; 4] = [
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
    Playlist {
        playlist: PlaylistSummary,
        is_user_playlist: bool,
    },
    PlaylistFolder(PlaylistFolder),
    LibraryViewAll(LibraryFilter),
}

impl AppView {
    pub fn title(&self) -> SharedString {
        match self {
            AppView::Home => "Home".into(),
            AppView::Explore => "Explore".into(),
            AppView::Feed => "Feed".into(),
            AppView::Favorites => "Loved Tracks".into(),
            AppView::Playlist { playlist, .. } => playlist.title.clone().into(),
            AppView::PlaylistFolder(folder) => folder.name.clone().into(),
            AppView::LibraryViewAll(filter) => filter.label().into(),
        }
    }
}

pub struct ViewSelected(pub AppView);
