use tidal_client::tidal_api::FavoriteKind;

use super::covers::{ALBUM_COVER_SIZES, PLAYLIST_COVER_SIZES, TRACK_COVER_SIZES};

const IS_PLAIN_ID: &str = "typeof(cover_id) = 'text' AND cover_id != ''
    AND cover_id NOT LIKE 'http%' AND cover_id NOT GLOB '*[^0-9A-Za-z-]*'";

pub(super) fn select_sizes() -> String {
    let groups = [
        ("track", &TRACK_COVER_SIZES[..]),
        ("playlist", &PLAYLIST_COVER_SIZES[..]),
        ("album", &ALBUM_COVER_SIZES[..]),
    ];
    let rows: Vec<_> = groups
        .iter()
        .flat_map(|(owner_kind, sizes)| {
            sizes
                .iter()
                .map(move |size| format!("SELECT '{owner_kind}' AS owner_kind, {size} AS size"))
        })
        .collect();
    rows.join(" UNION ALL ")
}

pub(super) fn select_current() -> String {
    "SELECT 'track' AS owner_kind, CAST(track_id AS TEXT) AS owner_id, cover_id
     FROM offline_tracks WHERE cover_id IS NOT NULL
     UNION ALL
     SELECT kind, id, cover_id FROM offline_collections
     WHERE kind != 'loved_tracks' AND cover_id IS NOT NULL"
        .into()
}

pub(super) fn select_candidates() -> String {
    "SELECT owner_kind, owner_id, cover_id FROM cover_candidates".into()
}

pub(super) fn select_new_candidates() -> String {
    format!(
        "SELECT 'track' AS owner_kind, CAST(track_id AS TEXT) AS owner_id,
                COALESCE(MAX(CASE WHEN cover_id = current_id THEN cover_id END),
                         MIN(cover_id)) AS cover_id
         FROM (
            SELECT t.track_id AS track_id, json_extract(i.item, '$.album.cover') AS cover_id,
                   t.cover_id AS current_id
            FROM offline_collection_items i
            JOIN offline_tracks t ON t.track_id = i.track_id
            WHERE NOT i.is_video AND json_valid(i.item)
            UNION ALL
            SELECT t.track_id, json_extract(f.item, '$.album.cover'), t.cover_id
            FROM favorites f
            JOIN offline_tracks t ON t.track_id = CAST(f.item_id AS INTEGER)
            WHERE f.kind = '{tracks}' AND json_valid(f.item)
         )
         WHERE {IS_PLAIN_ID}
         GROUP BY track_id
         UNION ALL
         SELECT 'playlist', id, cover_id FROM (
            SELECT id, COALESCE(NULLIF(json_extract(header, '$.squareImage'), ''),
                                NULLIF(json_extract(header, '$.image'), '')) AS cover_id
            FROM offline_collections WHERE kind = 'playlist' AND json_valid(header))
         WHERE {IS_PLAIN_ID}
         UNION ALL
         SELECT 'album', id, cover_id FROM (
            SELECT id, json_extract(header, '$.cover') AS cover_id
            FROM offline_collections WHERE kind = 'album' AND json_valid(header))
         WHERE {IS_PLAIN_ID}",
        tracks = FavoriteKind::Track.as_str()
    )
}

pub(super) fn select_adopted() -> String {
    let sizes = select_sizes();
    format!(
        "SELECT c.owner_kind, c.owner_id, c.cover_id
         FROM ({candidates}) c
         LEFT JOIN ({current}) o ON o.owner_kind = c.owner_kind AND o.owner_id = c.owner_id
         WHERE o.cover_id IS NULL OR (
            o.cover_id != c.cover_id
            AND EXISTS (SELECT 1 FROM offline_covers f
                        JOIN ({sizes}) s ON s.owner_kind = c.owner_kind AND s.size = f.size
                        WHERE f.cover_id = c.cover_id AND f.file_id IS NOT NULL)
            AND (SELECT COUNT(*) FROM offline_covers f
                 JOIN ({sizes}) s ON s.owner_kind = c.owner_kind AND s.size = f.size
                 WHERE f.cover_id = c.cover_id AND (f.file_id IS NOT NULL OR f.is_absent))
                = (SELECT COUNT(*) FROM ({sizes}) s WHERE s.owner_kind = c.owner_kind))",
        candidates = select_candidates(),
        current = select_current()
    )
}

pub(super) fn select_wanted() -> String {
    format!(
        "SELECT DISTINCT o.cover_id, s.size
         FROM (SELECT * FROM ({}) UNION SELECT * FROM ({})) o
         JOIN ({}) s ON s.owner_kind = o.owner_kind",
        select_current(),
        select_candidates(),
        select_sizes()
    )
}
