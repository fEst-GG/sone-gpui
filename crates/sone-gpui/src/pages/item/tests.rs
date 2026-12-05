use serde_json::json;

use super::{
    format_artist_album_subtitle, image, kind, resolve_action, subtitle, ItemAction, ItemKind,
};
use crate::navigation::AppView;
use serde_json::Value;

#[test]
fn items_are_told_apart_by_the_same_signals_as_the_web_ui() {
    let artist = json!({ "id": 1, "name": "A", "picture": "x-y" });
    let album = json!({ "id": 2, "title": "B", "cover": "c-d" });
    let playlist = json!({ "uuid": "u", "title": "P" });
    let mix = json!({ "id": "m1", "mixType": "DAILY_MIX", "title": "M" });
    let track = json!({ "id": 3, "title": "T", "duration": 1, "artist": {}, "album": {} });
    assert_eq!(kind(&artist, None), ItemKind::Artist);
    assert_eq!(kind(&album, None), ItemKind::Album);
    assert_eq!(kind(&playlist, None), ItemKind::Playlist);
    assert_eq!(kind(&mix, None), ItemKind::Mix);
    assert_eq!(kind(&track, None), ItemKind::Track);
    assert_eq!(kind(&album, Some("ARTIST_LIST")), ItemKind::Artist);
    assert_eq!(
        kind(&json!({ "type": "VIDEO", "id": 4 }), None),
        ItemKind::Video
    );
}

#[test]
fn subtitles_fall_back_from_text_infos_to_artists_to_creators() {
    assert_eq!(subtitle(&json!({ "subTitle": "Sub" }), None), "Sub");
    assert_eq!(
        subtitle(
            &json!({ "artists": [{ "name": "A" }, { "name": "B" }] }),
            None
        ),
        "A, B"
    );
    let playlist = json!({ "creator": { "id": 7 }, "numberOfTracks": 1 });
    assert_eq!(subtitle(&playlist, Some(7)), "By You \u{b7} 1 Track");
    let editorial = json!({ "creator": { "id": 0 }, "numberOfTracks": 12 });
    assert_eq!(subtitle(&editorial, None), "By TIDAL \u{b7} 12 Tracks");
    assert_eq!(subtitle(&json!({ "description": "d" }), None), "d");
}

#[test]
fn images_prefer_mix_images_then_covers_then_artist_pictures() {
    let mix = json!({ "images": { "SMALL": { "url": "s" }, "LARGE": { "url": "l" } } });
    assert_eq!(image(&mix, 320).unwrap().as_ref(), "s");
    assert_eq!(image(&mix, 1280).unwrap().as_ref(), "l");
    let album = json!({ "cover": "aa-bb" });
    assert_eq!(
        image(&album, 320).unwrap().as_ref(),
        "https://resources.tidal.com/images/aa/bb/320x320.jpg"
    );
    let artist = json!({ "picture": "cc-dd" });
    assert_eq!(
        image(&artist, 320).unwrap().as_ref(),
        "https://resources.tidal.com/images/cc/dd/320x320.jpg"
    );
    assert!(image(&json!({ "id": 1 }), 320).is_none());
}

#[test]
fn clicking_an_item_opens_the_view_that_matches_its_kind() {
    let open = |item: Value, section: Option<&str>| match resolve_action(&item, section) {
        ItemAction::Open(view) => Some(view),
        _ => None,
    };
    assert_eq!(
        open(json!({ "id": 5, "title": "Al", "cover": "a-b" }), None),
        Some(AppView::Album {
            album_id: 5,
            title: "Al".into()
        })
    );
    assert_eq!(
        open(json!({ "id": 9, "name": "Ar", "picture": "p" }), None),
        Some(AppView::Artist {
            artist_id: 9,
            name: "Ar".into()
        })
    );
    assert!(matches!(
        open(json!({ "mixId": "abc", "mixType": "DAILY", "title": "Mix" }), None),
        Some(AppView::Mix { mix_id, .. }) if mix_id == "abc"
    ));
    assert!(matches!(
        open(json!({ "uuid": "u1", "title": "Pl" }), None),
        Some(AppView::Playlist { .. })
    ));
    assert_eq!(
        open(json!({ "id": "tidal://my-collection/tracks" }), None),
        Some(AppView::Favorites)
    );
    assert!(matches!(
        resolve_action(
            &json!({ "id": 3, "duration": 1, "artist": {}, "album": {} }),
            None
        ),
        ItemAction::PlayTrack
    ));
}

#[test]
fn promo_cards_route_by_artifact_type() {
    let promo = json!({ "artifactId": "12", "type": "ALBUM", "shortHeader": "Feat" });
    assert!(matches!(
        resolve_action(&promo, None),
        ItemAction::Open(AppView::Album { album_id: 12, .. })
    ));
    let link = json!({ "artifactId": "https://example.com", "type": "EXTURL" });
    assert!(matches!(
        resolve_action(&link, None),
        ItemAction::OpenUrl(_)
    ));
    let wrapped_item = json!({ "type": "MAGAZINE", "data": { "artifactId": "u", "type": "PLAYLIST", "shortHeader": "H" } });
    assert!(matches!(
        resolve_action(&wrapped_item, None),
        ItemAction::Open(AppView::Playlist { .. })
    ));
}

#[test]
fn album_subtitles_on_an_artist_page_show_year_and_release_type() {
    let album =
        json!({ "releaseDate": "2024-05-01", "type": "EP", "artists": [{ "id": 1, "name": "A" }] });
    assert_eq!(
        format_artist_album_subtitle(&album, 1).unwrap(),
        "2024 \u{b7} EP"
    );
    assert_eq!(
        format_artist_album_subtitle(&album, 2).unwrap(),
        "A \u{b7} 2024"
    );
    assert!(format_artist_album_subtitle(&json!({}), 1).is_none());
}

#[test]
fn a_web_deep_link_and_the_onboarding_tasks_open_in_the_browser() {
    let resolve_url = |item: Value| match resolve_action(&item, Some("SHORTCUT_LIST")) {
        ItemAction::OpenUrl(url) => Some(url),
        _ => None,
    };
    let rewind = json!({ "_itemType": "DEEP_LINK", "id": "rewind_url", "url": "https://rewind.tidal.com/2026/a" });
    assert_eq!(
        resolve_url(rewind.clone()).as_deref(),
        Some("https://rewind.tidal.com/2026/a")
    );
    let wrapped =
        json!({ "type": "DEEP_LINK", "data": { "id": "x", "url": "HTTP://example.com" } });
    assert_eq!(resolve_url(wrapped).as_deref(), Some("HTTP://example.com"));
    assert_eq!(
        resolve_url(json!({ "_itemType": "DEEP_LINK", "url": "tidal://elsewhere" })),
        None
    );

    let task = |url: &str, kind: &str| json!({ "_itemType": kind, "actions": [{ "type": "APP_NAVIGATION", "url": url }] });
    assert_eq!(
        resolve_url(task("tidal://pick-artists", "TASK")).as_deref(),
        Some("https://tidal.com/pick-artists")
    );
    assert_eq!(
        resolve_url(task(
            "https://api.tidal.com/v2/onboarding/tmm/migration",
            "TASK"
        ))
        .as_deref(),
        Some("https://offer.tidal.com/playlist/migration/26180fa2974a442282303354c30853f3")
    );
    assert_eq!(resolve_url(task("tidal://something-else", "TASK")), None);
    assert_eq!(resolve_url(task("tidal://pick-artists", "DEEP_LINK")), None);
}

#[test]
fn the_rewind_shortcut_takes_the_yearly_cover_at_the_nearest_size() {
    let cover = |item: Value, size: u32| image(&item, size).map(|url| url.to_string());
    let rewind = json!({ "_itemType": "DEEP_LINK", "id": "rewind_url", "title": "Rewind 2026", "url": "https://rewind.tidal.com/2026/abc?x=1" });
    assert_eq!(
        cover(rewind.clone(), 160).as_deref(),
        Some("https://rewind.tidal.com/2026/rewind_cover_2026_267.jpg")
    );
    assert_eq!(
        cover(rewind.clone(), 400).as_deref(),
        Some("https://rewind.tidal.com/2026/rewind_cover_2026_533.jpg")
    );
    assert_eq!(
        cover(rewind, 640).as_deref(),
        Some("https://rewind.tidal.com/2026/rewind_cover_2026_1024.jpg")
    );
    let from_title = json!({ "_itemType": "DEEP_LINK", "id": "rewind_url", "title": "Your 2025 Rewind", "url": "https://rewind.tidal.com/recap" });
    assert_eq!(
        cover(from_title, 160).as_deref(),
        Some("https://rewind.tidal.com/2025/rewind_cover_2025_267.jpg")
    );
    let other = json!({ "_itemType": "DEEP_LINK", "title": "Rewind 2026", "url": "https://example.com/2026/" });
    assert_eq!(cover(other, 160), None);
}
