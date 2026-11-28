use super::ParameterKind::{Choice, Integer, IntegerList, Number, Text};
use super::{Parameter, ParameterKind, ToolDefinition};

const fn declare_required(
    name: &'static str,
    kind: ParameterKind,
    description: &'static str,
) -> Parameter {
    Parameter {
        name,
        kind,
        description,
        is_required: true,
    }
}

const fn declare_optional(
    name: &'static str,
    kind: ParameterKind,
    description: &'static str,
) -> Parameter {
    Parameter {
        name,
        kind,
        description,
        is_required: false,
    }
}

const fn declare_tool(
    name: &'static str,
    description: &'static str,
    parameters: &'static [Parameter],
) -> ToolDefinition {
    ToolDefinition {
        name,
        description,
        parameters,
    }
}

const SOURCE_TYPES: &[&str] = &["playlist", "album", "artist", "mix"];
const FAVORITE_ACTIONS: &[&str] = &["add", "remove"];
const PAGE_PARAMETERS: &[Parameter] = &[
    declare_optional(
        "limit",
        Integer,
        "Max items to return (default 50, max 100).",
    ),
    declare_optional("offset", Integer, "Items to skip (default 0)."),
];
const SOURCE_PARAMETERS: &[Parameter] = &[
    declare_required("source_type", Choice(SOURCE_TYPES), "Kind of source."),
    declare_required(
        "id",
        Text,
        "TIDAL ID of the source (playlist UUID for playlists).",
    ),
];
const FAVORITE_PARAMETERS: &[Parameter] = &[
    declare_required("id", Integer, "TIDAL ID of the item."),
    declare_required("action", Choice(FAVORITE_ACTIONS), "\"add\" or \"remove\"."),
];
const PLAYLIST_PARAMETERS: [Parameter; 2] = [
    declare_optional(
        "playlist_uuid",
        Text,
        "Playlist UUID (preferred when known).",
    ),
    declare_optional(
        "playlist_name",
        Text,
        "Playlist name, case-insensitive; used only if playlist_uuid is absent.",
    ),
];

pub static TOOLS: &[ToolDefinition] = &[
    declare_tool(
        "search_tracks",
        "Search the TIDAL catalog for tracks, albums, artists, and playlists. Returns up to `limit` of each.",
        &[
            declare_required("query", Text, "Search text."),
            declare_optional("limit", Integer, "Max results per kind (default 10, max 50)."),
        ],
    ),
    declare_tool(
        "get_track_radio",
        "Get tracks similar to a given track (TIDAL's recommendation engine).",
        &[
            declare_required("track_id", Integer, "TIDAL track ID."),
            declare_optional("limit", Integer, "Max tracks to return (default 10, max 50)."),
        ],
    ),
    declare_tool(
        "get_artist_top_tracks",
        "Get an artist's most-popular tracks.",
        &[
            declare_required("artist_id", Integer, "TIDAL artist ID."),
            declare_optional("limit", Integer, "Max tracks to return (default 10, max 50)."),
        ],
    ),
    declare_tool(
        "get_album_tracks",
        "Get the tracklist of an album (up to 200 tracks).",
        &[declare_required("album_id", Integer, "TIDAL album ID.")],
    ),
    declare_tool(
        "get_track_lyrics",
        "Get the lyrics of a track if available. Returns plain text and optional sync points.",
        &[declare_required("track_id", Integer, "TIDAL track ID.")],
    ),
    declare_tool(
        "get_favorite_tracks",
        "Get the user's favorite tracks, paginated. Returns track id, title, artist, album, and duration in seconds.",
        PAGE_PARAMETERS,
    ),
    declare_tool(
        "get_favorite_albums",
        "Get the user's favorite albums, paginated. Returns album id, title, artist, track count, and release year.",
        PAGE_PARAMETERS,
    ),
    declare_tool(
        "get_favorite_artists",
        "Get the user's favorite artists, paginated. Returns artist id and name.",
        PAGE_PARAMETERS,
    ),
    declare_tool(
        "is_track_favorited",
        "Check whether a track is in the user's favorites.",
        &[declare_required("track_id", Integer, "TIDAL track ID.")],
    ),
    declare_tool(
        "favorite_track",
        "Add or remove a track from the user's favorites. action: \"add\" or \"remove\".",
        FAVORITE_PARAMETERS,
    ),
    declare_tool(
        "favorite_album",
        "Add or remove an album from the user's favorites. action: \"add\" or \"remove\".",
        FAVORITE_PARAMETERS,
    ),
    declare_tool(
        "favorite_artist",
        "Add or remove an artist from the user's favorites. action: \"add\" or \"remove\".",
        FAVORITE_PARAMETERS,
    ),
    declare_tool(
        "get_user_playlists",
        "Get all playlists in the user's library, both owned and favorited (followed). Returns playlist uuid, title, and track count.",
        &[],
    ),
    declare_tool(
        "get_playlist_tracks",
        "Get all tracks in a playlist. Provide either playlist_uuid or playlist_name (case-insensitive).",
        &PLAYLIST_PARAMETERS,
    ),
    declare_tool(
        "create_playlist",
        "Create a new private playlist with optional initial tracks. Returns the new playlist's uuid.",
        &[
            declare_required("name", Text, "Playlist name (non-empty)."),
            declare_optional("description", Text, "Optional description."),
            declare_optional("track_ids", IntegerList, "Track IDs to add right after creation."),
        ],
    ),
    declare_tool(
        "update_playlist",
        "Rename a playlist or change its description.",
        &[
            declare_required("playlist_uuid", Text, "Playlist UUID."),
            declare_optional("name", Text, "New name."),
            declare_optional("description", Text, "New description."),
        ],
    ),
    declare_tool(
        "delete_playlist",
        "Permanently delete a playlist. Cannot be undone.",
        &[declare_required("playlist_uuid", Text, "Playlist UUID.")],
    ),
    declare_tool(
        "add_to_playlist",
        "Add tracks to an existing playlist (by uuid or name). Tracks already in the playlist are skipped.",
        &[
            PLAYLIST_PARAMETERS[0],
            PLAYLIST_PARAMETERS[1],
            declare_required("track_ids", IntegerList, "Track IDs to add (non-empty)."),
        ],
    ),
    declare_tool(
        "remove_track_from_playlist",
        "Remove a track from a playlist by its 0-based index in the tracklist.",
        &[
            declare_required("playlist_uuid", Text, "Playlist UUID."),
            declare_required("index", Integer, "0-based index of the track within the playlist."),
        ],
    ),
    declare_tool(
        "get_now_playing",
        "Get the current track, position, duration, and play state. Returns nowPlaying:null when no track is loaded.",
        &[],
    ),
    declare_tool(
        "get_queue",
        "Get the upcoming tracks in the play queue. Returns up to `limit` items from the front of the queue.",
        &[declare_optional("limit", Integer, "Max items to return (default 20, max 50).")],
    ),
    declare_tool(
        "play_tracks",
        "Play, queue, or insert tracks. action: \"play_now\" replaces the auto queue and plays immediately; \"queue\" appends to the Next-up list; \"play_next\" prepends to the Next-up list.",
        &[
            declare_required("track_ids", IntegerList, "TIDAL track IDs (non-empty)."),
            declare_required(
                "action",
                Choice(&["play_now", "queue", "play_next"]),
                "What to do with the tracks.",
            ),
        ],
    ),
    declare_tool(
        "play_source",
        "Play a playlist, album, artist's top tracks, or mix immediately, starting with its first 100 tracks.",
        SOURCE_PARAMETERS,
    ),
    declare_tool(
        "shuffle_source",
        "Shuffle and play the first 100 tracks of a playlist, album, artist's top tracks, or mix. Forces shuffle mode ON.",
        SOURCE_PARAMETERS,
    ),
    declare_tool("pause", "Pause playback.", &[]),
    declare_tool("resume", "Resume playback.", &[]),
    declare_tool("skip_next", "Skip to the next track.", &[]),
    declare_tool("skip_previous", "Go back to the previous track.", &[]),
    declare_tool("clear_queue", "Clear the play queue.", &[]),
    declare_tool("toggle_shuffle", "Toggle shuffle on/off.", &[]),
    declare_tool(
        "seek_to",
        "Seek to a position in the current track (seconds from start).",
        &[declare_required("position_seconds", Integer, "Seconds from the start of the track.")],
    ),
    declare_tool(
        "set_volume",
        "Set playback volume from 0.0 (silent) to 1.0 (max).",
        &[declare_required("level", Number, "Volume level from 0.0 to 1.0.")],
    ),
    declare_tool(
        "remove_from_queue",
        "Remove a specific track from the play queue by ID.",
        &[declare_required("track_id", Integer, "TIDAL track ID to remove from the queue.")],
    ),
    declare_tool(
        "set_repeat",
        "Set repeat mode. mode: \"off\", \"all\", or \"one\".",
        &[declare_required("mode", Choice(&["off", "all", "one"]), "Repeat mode.")],
    ),
];
