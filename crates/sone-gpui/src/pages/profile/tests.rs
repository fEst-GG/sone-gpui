use serde_json::json;

use super::{meta_line, parse_playlists, playlist_card_item, AppView};

#[test]
fn the_meta_line_joins_the_handle_and_the_fan_count() {
    assert_eq!(meta_line(Some("band"), Some(1)), "@band \u{b7} 1 fan");
    assert_eq!(meta_line(None, Some(2500)), "2.5K fans");
    assert_eq!(meta_line(Some(""), None), "");
}

#[test]
fn playlists_become_cards_that_open_the_playlist_view() {
    let profile = json!({ "publicPlaylists": [
        { "id": "u1", "title": "Mine", "numberOfTracks": 3, "coverUrl": "https://x/y.jpg" },
        { "title": "No id" }
    ]});
    let playlists = parse_playlists(&profile);
    assert_eq!(playlists.len(), 1);
    let card = playlist_card_item(&playlists[0], "Me");
    assert_eq!(super::super::item::subtitle(&card, None), "Me");
    assert!(matches!(
        super::super::item::action(&card, None),
        super::super::item::ItemAction::Open(AppView::Playlist { .. })
    ));
    assert_eq!(
        super::super::item::image(&card, 320).unwrap().as_ref(),
        "https://x/y.jpg"
    );
}
