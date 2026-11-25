use std::time::Instant;

use gpui_kit::*;
use sone_sync::{CollectionChanged, CollectionKind};

use super::{Layout, SCROLL_RESTORE_TIMEOUT};
use crate::allocator;
use crate::library::{FavoritesView, PlaylistView};
use crate::maximized_player::MaximizedPlayer;
use crate::navigation::{AppView, ViewSelected};
use crate::now_playing::Drawer;
use crate::pages;

impl Layout {
    pub(crate) fn navigate(&mut self, view: AppView, cx: &mut Context<Self>) {
        self.close_player_overlays(cx);
        if &view == self.history.current() {
            return;
        }
        self.remember_scroll_offset(cx);
        self.history.push(view);
        self.show_current(cx);
    }

    pub(crate) fn replace_current_view(&mut self, view: AppView, _: &mut Context<Self>) {
        self.history.replace_current(view);
    }

    fn close_player_overlays(&self, cx: &mut Context<Self>) {
        Drawer::global(cx).update(cx, |drawer, cx| drawer.close(cx));
        MaximizedPlayer::global(cx).update(cx, |state, cx| state.set_open(false, cx));
    }

    pub fn go_back(&mut self, cx: &mut Context<Self>) {
        self.remember_scroll_offset(cx);
        if self.history.go_back() {
            self.close_player_overlays(cx);
            self.show_current(cx);
        }
    }

    pub fn go_forward(&mut self, cx: &mut Context<Self>) {
        self.remember_scroll_offset(cx);
        if self.history.go_forward() {
            self.close_player_overlays(cx);
            self.show_current(cx);
        }
    }

    #[cfg(test)]
    pub fn scroll_offset(&self) -> f32 {
        -f32::from(self.scroll.0.offset().y)
    }

    #[cfg(test)]
    pub fn current_view(&self) -> &AppView {
        self.history.current()
    }

    pub(super) fn leave_removed_view(
        &mut self,
        change: &CollectionChanged,
        cx: &mut Context<Self>,
    ) {
        let current_id = match self.history.current() {
            AppView::Playlist { playlist, .. } => &playlist.uuid,
            AppView::PlaylistFolder(folder) => &folder.id,
            _ => return,
        };
        let is_removed = change.kind == CollectionKind::Library
            && change.changes.removed_ids.contains(current_id);
        if is_removed {
            self.navigate(AppView::Home, cx);
        }
    }

    pub(super) fn show_favorites(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.is_favorites_pending = false;
        let player = self.player.clone();
        let favorites_view = cx.new(|cx| FavoritesView::new(player, window, cx));
        self._page_subscription = Some(cx.subscribe(
            &favorites_view,
            |this, _, ViewSelected(view), cx| {
                this.navigate(view.clone(), cx);
            },
        ));
        self.favorites_view = Some(favorites_view);
    }

    pub(super) fn current_scroll_handle(&self, cx: &App) -> ScrollHandle {
        if let Some(playlist_view) = &self.playlist_view {
            return playlist_view.read(cx).scroll_handle().clone();
        }
        if let Some(favorites_view) = &self.favorites_view {
            return favorites_view.read(cx).scroll_handle().clone();
        }
        self.scroll.0.clone()
    }

    pub(super) fn remember_scroll_offset(&mut self, cx: &App) {
        if self.pending_restore.is_none() && !self.is_favorites_pending {
            let offset = -f32::from(self.current_scroll_handle(cx).offset().y);
            self.history.record_scroll_offset(offset.max(0.));
        }
    }

    pub(crate) fn refresh_page(&mut self, cx: &mut Context<Self>) {
        self.remember_scroll_offset(cx);
        self.show_current(cx);
        cx.notify();
    }

    pub(super) fn show_current(&mut self, cx: &mut Context<Self>) {
        let view = self.history.current().clone();
        self._page_subscription = None;
        self.favorites_view = None;
        self.is_favorites_pending = view == AppView::Favorites;
        self.page = None;
        self.playlist_view = match &view {
            AppView::Playlist {
                playlist,
                is_user_playlist,
            } => {
                let (playlist, is_user_playlist) = (playlist.clone(), *is_user_playlist);
                let player = self.player.clone();
                let playlist_view = cx.new(|cx| {
                    let mut playlist_view =
                        PlaylistView::new(playlist, is_user_playlist, player, cx);
                    playlist_view.load_tracks(cx);
                    playlist_view.load_recommendations(cx);
                    playlist_view
                });
                self._page_subscription = Some(cx.subscribe(
                    &playlist_view,
                    |this, _, ViewSelected(view), cx| {
                        this.navigate(view.clone(), cx);
                    },
                ));
                Some(playlist_view)
            }
            _ => None,
        };
        if self.playlist_view.is_none() && !self.is_favorites_pending {
            self.page = pages::build_page(&view, &self.player, &self.scroll, cx);
            self.scroll.0.set_offset(point(px(0.), px(0.)));
            self.gutter.unpin();
        }
        let target = self.history.scroll_offset();
        self.pending_restore = (target > 0.).then(|| (target, Instant::now()));
        if let (AppView::Search { query, .. }, Some(search_bar)) = (&view, &self.search_bar) {
            search_bar.update(cx, |search_bar, cx| search_bar.set_query(query, cx));
        }
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.set_current_view(view, cx));
        allocator::trim_soon(cx);
        cx.notify();
    }

    pub(super) fn restore_scroll(&mut self, window: &mut Window, cx: &App) {
        let Some((target, since)) = self.pending_restore else {
            return;
        };
        let handle = self.current_scroll_handle(cx);
        let is_scrolled = handle.offset().y != px(0.);
        if is_scrolled {
            self.pending_restore = None;
            return;
        }
        let is_reachable = f32::from(handle.max_offset().y) >= target;
        if is_reachable {
            handle.set_offset(point(px(0.), px(-target)));
            self.pending_restore = None;
        } else if since.elapsed() > SCROLL_RESTORE_TIMEOUT {
            self.pending_restore = None;
        } else {
            window.request_animation_frame();
        }
    }
}
