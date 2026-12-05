use gpui_kit::App;
use tidal_client::save_for_later::SaveForLaterRef;
use tidal_client::tidal_api::FavoriteKind;

use super::item::{MenuAction, MenuEntry, MenuItem};
use super::target::{is_unavailable, MediaTarget, MenuTarget, TrackTarget};
use crate::collection::Library;
use crate::playback::{is_video, ContentPrefs};
use crate::popup_menu::RowTone;
use crate::save_for_later::SavedForLater;

fn is_favorite(kind: FavoriteKind, id: &str, cx: &App) -> bool {
    Library::global(cx).read(cx).is_favorite(kind, id)
}

fn join_groups(groups: Vec<Vec<MenuItem>>) -> Vec<MenuEntry> {
    let mut entries = Vec::new();
    for group in groups.into_iter().filter(|group| !group.is_empty()) {
        if !entries.is_empty() {
            entries.push(MenuEntry::Divider);
        }
        entries.extend(group.into_iter().map(MenuEntry::Item));
    }
    entries
}

fn describe_save_for_later(is_saved: bool) -> MenuItem {
    if is_saved {
        MenuItem::new(
            MenuAction::ToggleSaveForLater,
            "icons/bookmark-minus.svg",
            "Remove from Save for Later",
        )
        .tone(RowTone::Accent)
    } else {
        MenuItem::new(
            MenuAction::ToggleSaveForLater,
            "icons/bookmark.svg",
            "Save for Later",
        )
    }
}

fn is_saved_for_later(reference: &SaveForLaterRef, frozen: Option<bool>, cx: &App) -> bool {
    frozen.unwrap_or_else(|| SavedForLater::contains(reference, cx))
}

pub fn list_entries(
    target: &MenuTarget,
    frozen_save_state: Option<bool>,
    cx: &App,
) -> Vec<MenuEntry> {
    match target {
        MenuTarget::Track(target) => list_track_entries(target, frozen_save_state, cx),
        MenuTarget::Media(target) => list_media_entries(target, frozen_save_state, cx),
        MenuTarget::Folder(folder) => list_folder_entries(&format!("folder-{}", folder.id), cx),
    }
}

fn list_track_entries(
    target: &TrackTarget,
    frozen_save_state: Option<bool>,
    cx: &App,
) -> Vec<MenuEntry> {
    let is_disabled = is_unavailable(&target.track)
        || is_video(&target.track)
        || ContentPrefs::current(cx).blocks(&target.track);
    let is_loved = is_favorite(target.favorite_kind(), &target.track.id.to_string(), cx);
    let love_item = if is_loved {
        MenuItem::new(
            MenuAction::ToggleFavorite,
            "icons/heart-filled.svg",
            "Remove from Loved tracks",
        )
        .tone(RowTone::Accent)
    } else {
        MenuItem::new(
            MenuAction::ToggleFavorite,
            "icons/heart.svg",
            "Add to Loved tracks",
        )
    };
    let mut radio_group = Vec::new();
    if target.has_radio() {
        radio_group.push(MenuItem::new(
            MenuAction::GoToRadio,
            "icons/radio.svg",
            "Go to track radio",
        ));
    }
    radio_group.push(describe_save_for_later(is_saved_for_later(
        &target.save_reference(),
        frozen_save_state,
        cx,
    )));
    let mut removal_group = Vec::new();
    if target.playlist.is_some() {
        removal_group.push(
            MenuItem::new(
                MenuAction::RemoveFromPlaylist,
                "icons/trash.svg",
                "Remove from playlist",
            )
            .tone(RowTone::Danger),
        );
    }
    join_groups(vec![
        vec![
            MenuItem::new(MenuAction::PlayNext, "icons/list-end.svg", "Play next")
                .disabled(is_disabled),
            MenuItem::new(
                MenuAction::AddToQueue,
                "icons/list-plus.svg",
                "Add to play queue",
            )
            .disabled(is_disabled),
        ],
        vec![
            MenuItem::new(
                MenuAction::AddToPlaylist,
                "icons/list-music.svg",
                "Add to playlist",
            ),
            love_item,
        ],
        radio_group,
        vec![MenuItem::new(MenuAction::Share, "icons/link.svg", "Share")],
        removal_group,
    ])
}

fn list_media_entries(
    target: &MediaTarget,
    frozen_save_state: Option<bool>,
    cx: &App,
) -> Vec<MenuEntry> {
    let mut playlist_group = vec![MenuItem::new(
        MenuAction::AddToPlaylist,
        "icons/list-music.svg",
        "Add to playlist",
    )];
    if matches!(target, MediaTarget::Playlist { .. }) {
        playlist_group.push(MenuItem::new(
            MenuAction::MoveToFolder,
            "icons/folder-input.svg",
            "Move to folder",
        ));
    }
    let favorite_group = target
        .favorite()
        .map(|(kind, id)| describe_favorite(kind, is_favorite(kind, &id, cx)))
        .into_iter()
        .collect();
    let mut pin_group: Vec<MenuItem> = target
        .pin_key()
        .and_then(|key| describe_pin(&key, cx))
        .into_iter()
        .collect();
    pin_group.push(describe_save_for_later(is_saved_for_later(
        &target.save_reference(),
        frozen_save_state,
        cx,
    )));
    let mut removal_group = Vec::new();
    if let MediaTarget::Playlist {
        is_user_playlist: true,
        ..
    } = target
    {
        removal_group.push(
            MenuItem::new(
                MenuAction::DeletePlaylist,
                "icons/trash.svg",
                "Delete playlist",
            )
            .tone(RowTone::Danger),
        );
    }
    let is_unplayable = matches!(target, MediaTarget::Video(_));
    join_groups(vec![
        vec![
            MenuItem::new(MenuAction::PlayNow, "icons/play.svg", "Play now")
                .disabled(is_unplayable),
            MenuItem::new(MenuAction::PlayNext, "icons/list-end.svg", "Play next")
                .disabled(is_unplayable),
            MenuItem::new(
                MenuAction::AddToQueue,
                "icons/list-plus.svg",
                "Add to play queue",
            )
            .disabled(is_unplayable),
        ],
        playlist_group,
        favorite_group,
        pin_group,
        vec![MenuItem::new(MenuAction::Share, "icons/link.svg", "Share")],
        removal_group,
    ])
}

fn describe_favorite(kind: FavoriteKind, is_favorite: bool) -> MenuItem {
    let (icon, label) = match (kind, is_favorite) {
        (FavoriteKind::Artist, true) => ("icons/user-check.svg", "Unfollow artist"),
        (FavoriteKind::Artist, false) => ("icons/user-plus.svg", "Follow artist"),
        (_, true) => ("icons/heart-filled.svg", "Remove from my library"),
        (_, false) => ("icons/heart.svg", "Add to my library"),
    };
    let tone = if is_favorite {
        RowTone::Accent
    } else {
        RowTone::Normal
    };
    MenuItem::new(MenuAction::ToggleFavorite, icon, label).tone(tone)
}

fn describe_pin(key: &str, cx: &App) -> Option<MenuItem> {
    let library = Library::global(cx);
    let library = library.read(cx);
    let (icon, label) = match library.is_pinned(key) {
        true => ("icons/pin-off.svg", "Unpin from the top"),
        false if library.can_pin(key) => ("icons/pin.svg", "Pin to the top"),
        false => return None,
    };
    Some(MenuItem::new(MenuAction::TogglePin, icon, label))
}

fn list_folder_entries(key: &str, cx: &App) -> Vec<MenuEntry> {
    join_groups(vec![
        describe_pin(key, cx).into_iter().collect(),
        vec![
            MenuItem::new(MenuAction::RenameFolder, "icons/pencil.svg", "Rename"),
            MenuItem::new(
                MenuAction::CreatePlaylist,
                "icons/list-music.svg",
                "Create playlist",
            ),
        ],
        vec![
            MenuItem::new(MenuAction::DeleteFolder, "icons/trash.svg", "Delete folder")
                .tone(RowTone::Danger),
        ],
    ])
}
