use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sone_core::ErrorKind;
use tidal_client::tidal_api::FavoriteKind;

use super::{FavoritesTab, FavoritesView};
use crate::button::Button;
use crate::collection::{describe_failure, Library};
use crate::empty_state::{EmptySize, EmptyState};
use crate::navigation::{AppView, ViewSelected};

impl FavoritesView {
    pub(super) fn render_empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let is_filtered = !self.videos.loved_positions.is_empty();
        let kind = self.tab.kind();
        let tab_tracks = match self.tab {
            FavoritesTab::Tracks => &self.tracks,
            FavoritesTab::Videos => &self.videos,
        };
        let error = match tab_tracks.is_read_failed {
            true => Some(ErrorKind::Internal),
            false => Library::global(cx).read(cx).favorites_error(kind),
        };
        let (icon, title, text) = match (self.tab, is_filtered) {
            _ if error.is_some() => (
                Some("icons/heart.svg"),
                "Couldn't load favorites",
                error
                    .and_then(|kind| describe_failure(kind, "Something went wrong. Try again."))
                    .unwrap_or("Unable to reach TIDAL. Check your internet connection.")
                    .to_string(),
            ),
            (FavoritesTab::Tracks, _) => (
                Some("icons/heart.svg"),
                "No loved tracks yet",
                "Heart tracks on TIDAL to see them here.".to_string(),
            ),
            (FavoritesTab::Videos, false) => (
                Some("icons/clapperboard.svg"),
                "No favorite videos yet",
                "Favorite a video and it'll show up here.".to_string(),
            ),
            (FavoritesTab::Videos, true) => (
                None,
                "No results",
                format!(
                    "No videos match “{}”.",
                    self.filter.read(cx).text(cx).trim()
                ),
            ),
        };
        let has_link = kind == FavoriteKind::Video && !is_filtered && error.is_none();
        EmptyState::new(title)
            .size(EmptySize::Large)
            .message(text)
            .selector("favorites-empty")
            .when_some(icon, |this, icon| this.icon(icon))
            .when(has_link, |this| {
                this.action(
                    div().mt_5().child(
                        Button::new("go-to-videos", "Go to videos")
                            .selector("go-to-videos")
                            .on_click(
                                cx.listener(|_, _, _, cx| cx.emit(ViewSelected(AppView::Explore))),
                            ),
                    ),
                )
            })
            .into_any_element()
    }
}
