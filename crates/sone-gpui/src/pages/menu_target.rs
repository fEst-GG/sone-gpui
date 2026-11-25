use gpui_kit::App;
use serde_json::Value;
use tidal_client::tidal_api::TidalTrack;

use super::item::{self, ItemKind};
use super::json::JsonExt;
use super::loading::CurrentUser;
use crate::collection::Library;
use crate::header::suggestions::DirectHit;
use crate::menu::{MediaTarget, MenuTarget, TrackTarget};
use crate::navigation::{AppView, PlaylistSummary};

pub fn build_menu_target(item: &Value, section_type: Option<&str>, cx: &App) -> Option<MenuTarget> {
    if item::is_my_tracks(item) {
        return None;
    }
    let to_media = |target| Some(MenuTarget::Media(target));
    match item::kind(item, section_type) {
        ItemKind::Album => to_media(MediaTarget::Album {
            album_id: item.count("id")?,
            title: item::title(item),
        }),
        ItemKind::Playlist => {
            let playlist = item::parse_playlist_summary(item)?;
            to_media(build_playlist_media_target(playlist, cx))
        }
        ItemKind::Artist => to_media(MediaTarget::Artist {
            artist_id: item.count("id").filter(|id| *id != 0)?,
            name: item::title(item),
        }),
        ItemKind::Mix => match item::build_mix_view(item)? {
            AppView::Mix {
                mix_id,
                info: Some(info),
            } => to_media(MediaTarget::Mix { mix_id, info }),
            _ => None,
        },
        ItemKind::Video => {
            let track = serde_json::from_value::<TidalTrack>(item.clone()).ok()?;
            to_media(MediaTarget::Video(Box::new(track)))
        }
        ItemKind::Track => {
            let track = serde_json::from_value::<TidalTrack>(item.clone()).ok()?;
            Some(MenuTarget::Track(Box::new(TrackTarget {
                track,
                playlist: None,
            })))
        }
        ItemKind::Folder => match item::build_folder_view(item)? {
            AppView::PlaylistFolder(folder) => Some(MenuTarget::Folder(folder)),
            _ => None,
        },
        _ => None,
    }
}

pub fn build_hit_menu_target(hit: &DirectHit, cx: &App) -> MenuTarget {
    match hit {
        DirectHit::Artist { id, name, .. } => MenuTarget::Media(MediaTarget::Artist {
            artist_id: *id,
            name: name.clone(),
        }),
        DirectHit::Album { id, title, .. } => MenuTarget::Media(MediaTarget::Album {
            album_id: *id,
            title: title.clone(),
        }),
        DirectHit::Track { track, .. } => MenuTarget::Track(Box::new(TrackTarget {
            track: (**track).clone(),
            playlist: None,
        })),
        DirectHit::Playlist {
            uuid, title, image, ..
        } => MenuTarget::Media(build_playlist_media_target(
            PlaylistSummary {
                uuid: uuid.clone(),
                title: title.clone(),
                image: image.clone(),
                ..Default::default()
            },
            cx,
        )),
    }
}

fn build_playlist_media_target(playlist: PlaylistSummary, cx: &App) -> MediaTarget {
    let user_id = cx.try_global::<CurrentUser>().and_then(|user| user.0);
    let is_user_playlist = Library::global(cx)
        .read(cx)
        .list_own_playlists(user_id)
        .iter()
        .any(|own| own.uuid == playlist.uuid);
    MediaTarget::Playlist {
        playlist,
        is_user_playlist,
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;
    use serde_json::json;

    use super::build_menu_target;
    use crate::collection::test_support::open_library;
    use crate::menu::{MediaTarget, MenuTarget};

    #[gpui_kit::test]
    fn page_items_map_to_the_menu_target_of_their_kind(cx: &mut TestAppContext) {
        open_library(cx, |_| {});
        let targets = cx.update(|cx| {
            vec![
                build_menu_target(&json!({ "id": 5, "title": "Discovery" }), None, cx),
                build_menu_target(&json!({ "uuid": "pl-1", "title": "Essentials" }), None, cx),
                build_menu_target(
                    &json!({ "id": 9, "name": "Daft Punk", "picture": null }),
                    None,
                    cx,
                ),
                build_menu_target(
                    &json!({ "mixId": "mix-1", "title": "Daily Mix", "mixType": "DAILY_MIX" }),
                    None,
                    cx,
                ),
                build_menu_target(
                    &json!({ "type": "DEEP_LINK", "data": { "url": "tidal://x" } }),
                    None,
                    cx,
                ),
            ]
        });
        assert!(matches!(
            &targets[0],
            Some(MenuTarget::Media(MediaTarget::Album { album_id: 5, .. }))
        ));
        assert!(matches!(
            &targets[1],
            Some(MenuTarget::Media(MediaTarget::Playlist { playlist, .. })) if playlist.uuid == "pl-1"
        ));
        assert!(matches!(
            &targets[2],
            Some(MenuTarget::Media(MediaTarget::Artist { artist_id: 9, .. }))
        ));
        assert!(matches!(
            &targets[3],
            Some(MenuTarget::Media(MediaTarget::Mix { mix_id, .. })) if mix_id == "mix-1"
        ));
        assert!(targets[4].is_none());
    }
}
