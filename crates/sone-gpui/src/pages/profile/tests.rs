use gpui_kit::{AppContext, TestAppContext};
use serde_json::json;

use super::{build_playlist_card_item, format_meta_line, parse_playlists, AppView, ProfileView};
use crate::pages::loading::LoadState;
use crate::pages::test_support::{is_shown, open_page, open_player};

#[test]
fn the_meta_line_joins_the_handle_and_the_fan_count() {
    assert_eq!(
        format_meta_line(Some("band"), Some(1)),
        "@band \u{b7} 1 fan"
    );
    assert_eq!(format_meta_line(None, Some(2500)), "2.5K fans");
    assert_eq!(format_meta_line(Some(""), None), "");
}

#[test]
fn playlists_become_cards_that_open_the_playlist_view() {
    let profile = json!({ "publicPlaylists": [
        { "id": "u1", "title": "Mine", "numberOfTracks": 3, "coverUrl": "https://x/y.jpg" },
        { "title": "No id" }
    ]});
    let playlists = parse_playlists(&profile);
    assert_eq!(playlists.len(), 1);
    let card = build_playlist_card_item(&playlists[0], "Me");
    assert_eq!(super::super::item::subtitle(&card, None), "Me");
    assert!(matches!(
        super::super::item::resolve_action(&card, None),
        super::super::item::ItemAction::Open(AppView::Playlist { .. })
    ));
    assert_eq!(
        super::super::item::image(&card, 320).unwrap().as_ref(),
        "https://x/y.jpg"
    );
}

#[gpui_kit::test]
fn a_profile_loads_behind_eight_playlists_and_two_social_links(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let view = cx.new(|cx| ProfileView::new(player, cx));
    let cx = open_page(cx, view.clone().into());
    view.update(cx, |view, cx| {
        view.state = LoadState::Loading;
        cx.notify();
    });

    assert!(is_shown(cx, "skeleton-profile-card-7"));
    assert!(!is_shown(cx, "skeleton-profile-card-8"));
    assert!(is_shown(cx, "skeleton-profile-social-1"));
    assert!(!is_shown(cx, "skeleton-profile-social-2"));
}
