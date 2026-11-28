use gpui_kit::*;
use sone_sync::{CollectionChanged, CollectionKind};

use super::page_area::PageContent;
use super::Layout;
use crate::allocator;
use crate::library::{FavoritesView, PlaylistView};
use crate::maximized_player::MaximizedPlayer;
use crate::navigation::{AppView, ViewSelected};
use crate::now_playing::Drawer;
use crate::pages;

impl Layout {
    pub(crate) fn navigate(&mut self, view: AppView, cx: &mut Context<Self>) {
        self.close_player_overlays(cx);
        if view.is_same_page(self.history.current()) {
            if let Some(track_id) = view.track_focus_id() {
                let focused = self.history.current().clone().with_track_focus(track_id);
                self.history.replace_current(focused);
                self.history.record_scroll_offset(0.);
                self.show_current(cx);
            }
            return;
        }
        self.remember_scroll_offset(cx);
        self.history.push(view);
        self.show_current(cx);
    }

    pub(crate) fn replace_current_view(&mut self, view: AppView, _: &mut Context<Self>) {
        self.history.replace_current(view);
    }

    pub(super) fn close_player_overlays(&self, cx: &mut Context<Self>) {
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
    pub fn scroll_offset(&self, cx: &App) -> f32 {
        -f32::from(self.current_scroll_handle(cx).offset().y)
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
        let track_id = self.favorites_focus_track_id.take();
        let favorites_view =
            cx.new(|cx| FavoritesView::new(player, window, cx).with_track_focus(track_id));
        self._page_subscription = Some(cx.subscribe(
            &favorites_view,
            |this, _, ViewSelected(view), cx| {
                this.navigate(view.clone(), cx);
            },
        ));
        let content = PageContent::SelfScrolled {
            scroll_handle: favorites_view.read(cx).scroll_handle().clone(),
            view: favorites_view.clone().into(),
        };
        self.page_area
            .update(cx, |page_area, cx| page_area.show(Some(content), cx));
        self.favorites_view = Some(favorites_view);
    }

    pub(super) fn current_scroll_handle(&self, cx: &App) -> ScrollHandle {
        self.page_area.read(cx).scroll_handle().clone()
    }

    pub(super) fn remember_scroll_offset(&mut self, cx: &App) {
        if !self.page_area.read(cx).is_restoring_scroll() && !self.is_favorites_pending {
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
        let focused_view = self.history.current().clone();
        let track_focus_id = focused_view.track_focus_id();
        let view = focused_view.without_track_focus();
        self.history.replace_current(view.clone());
        self._page_subscription = None;
        self.favorites_view = None;
        self.is_favorites_pending = view == AppView::Favorites;
        self.favorites_focus_track_id = track_focus_id.filter(|_| self.is_favorites_pending);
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
                        PlaylistView::new(playlist, is_user_playlist, player, cx)
                            .with_track_focus(track_focus_id);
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
            let scroll = self.page_area.read(cx).page_scroll().clone();
            self.page = pages::build_page(&view, track_focus_id, &self.player, &scroll, cx);
        }
        let playlist_content = self.playlist_view.as_ref().map(|playlist_view| {
            let scroll_handle = playlist_view.read(cx).scroll_handle().clone();
            PageContent::SelfScrolled {
                view: playlist_view.clone().into(),
                scroll_handle,
            }
        });
        let page = self.page.as_ref();
        let content =
            playlist_content.or_else(|| page.map(|page| PageContent::Scrolled(page.view.clone())));
        let offset = self.history.scroll_offset();
        self.page_area.update(cx, |page_area, cx| {
            page_area.show(content, cx);
            page_area.restore_scroll_to(offset, cx);
        });
        if let (AppView::Search { query, .. }, Some(search_bar)) = (&view, &self.search_bar) {
            search_bar.update(cx, |search_bar, cx| search_bar.set_query(query, cx));
        }
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.set_current_view(view, cx));
        allocator::trim_soon(cx);
        cx.notify();
    }
}
