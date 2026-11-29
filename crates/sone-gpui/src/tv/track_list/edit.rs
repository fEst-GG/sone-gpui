use gpui_kit::*;

use super::TvTrackList;
use crate::appearance::DerivedTheme;
use crate::collection::Library;
use crate::menu::{DeletionTarget, MenuHost, PlaylistDraft};
use crate::navigation::PlaylistSummary;
use crate::pages::play::MediaTarget;
use crate::pages::CurrentUser;
use crate::tv::button::{render_button, ButtonStyle};

impl TvTrackList {
    pub(super) fn refresh_own_playlist(&mut self, cx: &mut Context<Self>) {
        self.own_playlist = self.find_own_playlist(cx);
        cx.notify();
    }

    fn find_own_playlist(&self, cx: &App) -> Option<PlaylistSummary> {
        let MediaTarget::Playlist(uuid) = &self.target else {
            return None;
        };
        let user_id = cx.try_global::<CurrentUser>().and_then(|user| user.0)?;
        Library::global(cx)
            .read(cx)
            .list_own_playlists(Some(user_id))
            .iter()
            .find(|playlist| &playlist.uuid == uuid)
            .map(PlaylistSummary::from)
    }

    pub(super) fn render_edit_buttons(
        &self,
        playlist: PlaylistSummary,
        theme: &DerivedTheme,
    ) -> [impl IntoElement; 2] {
        let target = DeletionTarget::Playlist {
            uuid: playlist.uuid.clone(),
            title: playlist.title.clone(),
        };
        let rename_button = render_button(
            &self.ring,
            "tv-list-rename",
            Some("icons/pencil.svg"),
            Some("Rename".into()),
            ButtonStyle::Plain,
            theme,
        )
        .group("tv-track-actions")
        .scroller(&self.scroll)
        .on_press(move |window, cx| {
            MenuHost::open_playlist_dialog(PlaylistDraft::Existing(playlist.clone()), window, cx);
        });
        let delete_button = render_button(
            &self.ring,
            "tv-list-delete",
            Some("icons/trash.svg"),
            Some("Delete playlist".into()),
            ButtonStyle::Plain,
            theme,
        )
        .group("tv-track-actions")
        .scroller(&self.scroll)
        .on_press(move |window, cx| {
            MenuHost::open_confirmation(target.clone(), window, cx);
        });
        [rename_button, delete_button]
    }
}
