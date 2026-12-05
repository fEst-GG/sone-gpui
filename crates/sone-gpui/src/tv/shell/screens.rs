use gpui_kit::*;

use super::TvShell;
use crate::navigation::AppView;
use crate::pages::explore::EXPLORE_PATH;
use crate::tv::artist::TvArtist;
use crate::tv::collection::TvCollection;
use crate::tv::feed::TvFeed;
use crate::tv::item_screen::TvItemScreen;
use crate::tv::page::TvPage;
use crate::tv::profile::TvProfile;
use crate::tv::save_for_later::TvSaveForLater;
use crate::tv::search::TvSearch;
use crate::tv::track_list::{resolve_track_target, TvTrackList};
use crate::tv::TvRequest;

impl TvShell {
    pub(super) fn build_screen(
        &self,
        view: AppView,
        cx: &mut Context<Self>,
    ) -> (AnyView, Subscription) {
        let (player, ring) = (self.player.clone(), self.ring.clone());
        if let Some(target) = resolve_track_target(&view) {
            let screen = cx.new(|cx| TvTrackList::new(target, view.title(), player, ring, cx));
            return Self::subscribe_screen(screen, cx);
        }
        let page = match &view {
            AppView::Explore => Some((EXPLORE_PATH.to_string(), view.title())),
            AppView::ExplorePage { api_path, title } => {
                Some((api_path.clone(), title.clone().into()))
            }
            AppView::ViewAll {
                api_path,
                title,
                artist_id: None,
            } => Some((api_path.clone(), title.clone().into())),
            _ => None,
        };
        match &view {
            AppView::Feed => return Self::subscribe_screen(cx.new(|cx| TvFeed::new(ring, cx)), cx),
            AppView::Profile => {
                let screen = cx.new(|cx| TvProfile::new(player, ring, cx));
                return Self::subscribe_screen(screen, cx);
            }
            AppView::Search { query, .. } => {
                let query = query.clone();
                let screen = cx.new(|cx| TvSearch::new(query, player, ring, cx));
                return Self::subscribe_screen(screen, cx);
            }
            AppView::SaveForLater => {
                let screen = cx.new(|cx| TvSaveForLater::new(player, ring, cx));
                return Self::subscribe_screen(screen, cx);
            }
            AppView::Library => {
                let screen = cx.new(|cx| TvCollection::new(player, ring, cx));
                return Self::subscribe_screen(screen, cx);
            }
            _ => {}
        }
        if let Some((api_path, title)) = page {
            let screen = cx.new(|cx| TvPage::new(api_path, title, player, ring, cx));
            return Self::subscribe_screen(screen, cx);
        }
        if let AppView::Artist { artist_id, name } = &view {
            let screen =
                cx.new(|cx| TvArtist::new(*artist_id, name.clone().into(), player, ring, cx));
            return Self::subscribe_screen(screen, cx);
        }
        Self::subscribe_screen(cx.new(|_| TvItemScreen::new(view)), cx)
    }

    fn subscribe_screen<V: Render + EventEmitter<TvRequest>>(
        screen: Entity<V>,
        cx: &mut Context<Self>,
    ) -> (AnyView, Subscription) {
        let subscription = cx.subscribe(&screen, |this, _, request, cx| {
            this.handle_request(request, cx)
        });
        (screen.into(), subscription)
    }
}
