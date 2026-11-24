use sone_store::{Folder, Playlist};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlaylistSummary {
    pub uuid: String,
    pub title: String,
    pub description: Option<String>,
    pub image: Option<String>,
    pub duration: Option<u32>,
    pub is_public: bool,
    pub number_of_tracks: Option<u32>,
    pub number_of_videos: Option<u32>,
    pub creator_id: Option<u64>,
    pub creator_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlaylistFolder {
    pub id: String,
    pub name: String,
    pub total_number_of_items: Option<u32>,
}

impl From<&Playlist> for PlaylistSummary {
    fn from(playlist: &Playlist) -> Self {
        Self {
            uuid: playlist.uuid.clone(),
            title: playlist.title.clone(),
            description: playlist.description.clone(),
            image: playlist.image.clone(),
            duration: playlist.duration,
            is_public: playlist.is_public,
            number_of_tracks: playlist.number_of_tracks,
            number_of_videos: playlist.number_of_videos,
            creator_id: playlist.creator_id,
            creator_name: playlist.creator_name.clone(),
        }
    }
}

impl From<&Folder> for PlaylistFolder {
    fn from(folder: &Folder) -> Self {
        Self {
            id: folder.id.clone(),
            name: folder.name.clone(),
            total_number_of_items: Some(folder.number_of_items),
        }
    }
}

pub fn format_playlist_count(
    number_of_tracks: Option<u32>,
    number_of_videos: Option<u32>,
) -> String {
    let tracks = number_of_tracks.unwrap_or(0);
    let videos = number_of_videos.unwrap_or(0);
    let mut parts = Vec::new();
    if videos > 0 {
        parts.push(format!(
            "{videos} Video{}",
            if videos == 1 { "" } else { "s" }
        ));
    }
    if tracks > 0 {
        parts.push(format!(
            "{tracks} Track{}",
            if tracks == 1 { "" } else { "s" }
        ));
    }
    if parts.is_empty() {
        parts.push("0 Tracks".to_string());
    }
    parts.join(" · ")
}

pub fn format_folder_subtitle(count: Option<u32>) -> String {
    match count {
        None => "Folder".to_string(),
        Some(1) => "1 playlist".to_string(),
        Some(n) => format!("{n} playlists"),
    }
}

pub fn is_own_playlist(playlist: &PlaylistSummary, user_id: Option<u64>) -> bool {
    match user_id {
        None => true,
        Some(user_id) => playlist.creator_id == Some(user_id),
    }
}

pub fn resolve_creator_name(playlist: &PlaylistSummary) -> Option<String> {
    match (&playlist.creator_name, playlist.creator_id) {
        (Some(name), _) if !name.is_empty() => Some(name.clone()),
        (_, Some(0)) => Some("TIDAL".to_string()),
        _ => None,
    }
}

pub fn format_playlist_subtitle(playlist: &PlaylistSummary, user_id: Option<u64>) -> String {
    let creator = if is_own_playlist(playlist, user_id) {
        Some("You".to_string())
    } else {
        resolve_creator_name(playlist)
    };
    let count = playlist
        .number_of_tracks
        .map(|_| format_playlist_count(playlist.number_of_tracks, playlist.number_of_videos));
    let subtitle = [creator, count]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    if subtitle.is_empty() {
        "Playlist".to_string()
    } else {
        subtitle
    }
}

#[cfg(test)]
mod tests {
    use super::{
        format_folder_subtitle, format_playlist_count, format_playlist_subtitle, PlaylistSummary,
    };

    fn make_summary(creator_id: Option<u64>, creator_name: Option<&str>) -> PlaylistSummary {
        PlaylistSummary {
            uuid: "uuid".into(),
            title: "Mix".into(),
            number_of_tracks: Some(3),
            creator_id,
            creator_name: creator_name.map(str::to_string),
            ..Default::default()
        }
    }

    #[test]
    fn count_labels_match_the_web_wording() {
        assert_eq!(format_playlist_count(Some(1), None), "1 Track");
        assert_eq!(
            format_playlist_count(Some(12), Some(2)),
            "2 Videos · 12 Tracks"
        );
        assert_eq!(format_playlist_count(None, None), "0 Tracks");
        assert_eq!(format_folder_subtitle(None), "Folder");
        assert_eq!(format_folder_subtitle(Some(1)), "1 playlist");
        assert_eq!(format_folder_subtitle(Some(0)), "0 playlists");
    }

    #[test]
    fn subtitles_name_the_creator_unless_the_playlist_is_yours() {
        assert_eq!(
            format_playlist_subtitle(&make_summary(Some(7), None), Some(7)),
            "You · 3 Tracks"
        );
        assert_eq!(
            format_playlist_subtitle(&make_summary(Some(0), None), Some(7)),
            "TIDAL · 3 Tracks"
        );
        assert_eq!(
            format_playlist_subtitle(&make_summary(Some(9), Some("Ana")), Some(7)),
            "Ana · 3 Tracks"
        );
        let mut unknown_count = make_summary(Some(9), None);
        unknown_count.number_of_tracks = None;
        assert_eq!(
            format_playlist_subtitle(&unknown_count, Some(7)),
            "Playlist"
        );
    }
}
