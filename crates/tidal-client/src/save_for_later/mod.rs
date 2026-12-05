mod artwork;
mod document;
mod duration;
mod parse;

use serde_json::Value;

pub(crate) use document::{
    list_track_ids, merge_tracks_doc, read_document, read_next_cursor, read_refs,
    SaveForLaterDocument,
};
pub(crate) use parse::parse_page;

pub const MAX_REFS_PER_REQUEST: usize = 20;
pub const MAX_ID_PAGES: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SaveForLaterType {
    Track,
    Album,
    Artist,
    Playlist,
    Video,
}

impl SaveForLaterType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Track => "tracks",
            Self::Album => "albums",
            Self::Artist => "artists",
            Self::Playlist => "playlists",
            Self::Video => "videos",
        }
    }

    pub fn from_resource_type(resource_type: &str) -> Option<Self> {
        [
            Self::Track,
            Self::Album,
            Self::Artist,
            Self::Playlist,
            Self::Video,
        ]
        .into_iter()
        .find(|candidate| candidate.as_str() == resource_type)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SaveForLaterRef {
    pub kind: SaveForLaterType,
    pub id: String,
}

impl SaveForLaterRef {
    pub fn new(kind: SaveForLaterType, id: impl ToString) -> Self {
        Self {
            kind,
            id: id.to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SavedKind {
    Track,
    Album,
    Artist,
    Playlist,
    Mix,
    Video,
}

impl SavedKind {
    pub const FILTERS: [Self; 6] = [
        Self::Album,
        Self::Track,
        Self::Artist,
        Self::Playlist,
        Self::Mix,
        Self::Video,
    ];

    pub fn filter_label(self) -> &'static str {
        match self {
            Self::Album => "Albums",
            Self::Track => "Tracks",
            Self::Artist => "Artists",
            Self::Playlist => "Playlists",
            Self::Mix => "Mixes & Radio",
            Self::Video => "Videos",
        }
    }

    pub fn eyebrow(self) -> &'static str {
        match self {
            Self::Album => "Album",
            Self::Track => "Track",
            Self::Artist => "Artist",
            Self::Playlist => "Playlist",
            Self::Mix => "Mix",
            Self::Video => "Video",
        }
    }
}

/// `raw` is a v1-shaped card item, the same shape the page grids already consume.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedItem {
    pub reference: SaveForLaterRef,
    pub kind: SavedKind,
    pub added_at: String,
    pub raw: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SavedItemsPage {
    pub items: Vec<SavedItem>,
    pub next_cursor: Option<String>,
}

#[cfg(test)]
mod parse_tests;
