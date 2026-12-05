mod album;
pub mod api;
pub(crate) mod artist;
mod artist_tracks;
pub mod banner;
mod card_row;
pub mod cards;
pub mod controls;
pub mod detail;
pub mod detail_header;
pub(crate) mod explore;
pub(crate) mod feed;
mod grid_section;
mod home;
mod horizontal_scroll;
pub mod item;
mod item_grid;
pub mod json;
pub(crate) mod library_all;
pub mod links;
pub mod load_error;
pub mod loading;
pub mod measure;
pub(crate) mod media_card;
pub mod menu_target;
mod mix;
pub mod not_found;
pub mod page;
pub mod play;
pub(crate) mod profile;
pub mod profile_art;
mod profile_playlists;
mod save_for_later;
mod scroll_anchor;
mod search;
mod sections;
pub mod skeleton;
pub mod text;
pub(crate) mod track_focus;
mod view_all;

use gpui_kit::*;

use crate::navigation::{AppView, ViewReplaced, ViewSelected};
use crate::playback::Player;

pub(crate) use card_row::{collect_row_tracks, play_row_track, resolve_section_hint};
pub(crate) use home::{parse_tabs, HomeFeedCache, HomeTab};
pub use loading::CurrentUser;
pub(crate) use scroll_anchor::ScrollAnchor;

pub fn reset_caches(cx: &mut App) {
    cx.set_global(home::HomeFeedCache::default());
}

#[derive(Clone)]
pub struct PageScroll(pub ScrollHandle);

impl PageScroll {
    pub fn is_near_bottom(&self, distance: f32) -> bool {
        let max = f32::from(self.0.max_offset().y);
        let offset = -f32::from(self.0.offset().y);
        max > 0. && max - offset < distance
    }
}

pub struct Page {
    pub view: AnyView,
    pub _subscription: Subscription,
}

fn mount<T: Render + EventEmitter<ViewSelected>>(
    entity: Entity<T>,
    cx: &mut Context<crate::shell::Layout>,
) -> Page {
    let subscription = cx.subscribe(&entity, |layout, _, ViewSelected(view), cx| {
        layout.navigate(view.clone(), cx);
    });
    Page {
        view: entity.into(),
        _subscription: subscription,
    }
}

pub fn build_page(
    view: &AppView,
    focus_track_id: Option<u64>,
    player: &Entity<Player>,
    scroll: &PageScroll,
    cx: &mut Context<crate::shell::Layout>,
) -> Option<Page> {
    let player = player.clone();
    let scroll = scroll.clone();
    match view {
        AppView::NotFound => Some(mount(cx.new(|_| not_found::NotFound), cx)),
        AppView::TrackFocus { view, track_id } => {
            build_page(view, Some(*track_id), &player, &scroll, cx)
        }
        AppView::Album { album_id, title } => {
            let (album_id, title) = (*album_id, title.clone());
            Some(mount(
                cx.new(|cx| {
                    album::AlbumView::new(album_id, title, player, scroll, focus_track_id, cx)
                }),
                cx,
            ))
        }
        AppView::Mix { mix_id, info } => {
            let (mix_id, info) = (mix_id.clone(), info.clone());
            Some(mount(
                cx.new(|cx| {
                    mix::MixView::new(mix_id, info, player, scroll, cx)
                        .with_track_focus(focus_track_id)
                }),
                cx,
            ))
        }
        AppView::ViewAll {
            title,
            api_path,
            artist_id,
        } => {
            let (title, api_path, artist_id) = (title.clone(), api_path.clone(), *artist_id);
            Some(mount(
                cx.new(|cx| {
                    view_all::ViewAllView::new(title, api_path, artist_id, player, scroll, cx)
                }),
                cx,
            ))
        }
        AppView::Artist { artist_id, name } => {
            let (artist_id, name) = (*artist_id, name.clone());
            Some(mount(
                cx.new(|cx| artist::ArtistView::new(artist_id, name, player, scroll, cx)),
                cx,
            ))
        }
        AppView::ArtistTracks {
            artist_id,
            artist_name,
        } => {
            let (artist_id, artist_name) = (*artist_id, artist_name.clone());
            Some(mount(
                cx.new(|cx| {
                    artist_tracks::ArtistTracksView::new(artist_id, artist_name, player, scroll, cx)
                        .with_track_focus(focus_track_id)
                }),
                cx,
            ))
        }
        AppView::Explore => Some(mount(cx.new(explore::ExploreView::new), cx)),
        AppView::ExplorePage { api_path, title } => {
            let (api_path, title) = (api_path.clone(), title.clone());
            Some(mount(
                cx.new(|cx| explore::ExploreSubView::new(api_path, title, player, cx)),
                cx,
            ))
        }
        AppView::Feed => Some(mount(cx.new(|cx| feed::FeedView::new(player, cx)), cx)),
        AppView::SaveForLater => Some(mount(
            cx.new(|cx| save_for_later::SaveForLaterView::new(player, scroll, cx)),
            cx,
        )),
        AppView::Profile => Some(mount(
            cx.new(|cx| profile::ProfileView::new(player, cx)),
            cx,
        )),
        AppView::ProfilePlaylists {
            playlists,
            profile_name,
        } => {
            let (playlists, profile_name) = (playlists.clone(), profile_name.clone());
            Some(mount(
                cx.new(|cx| {
                    profile_playlists::ProfilePlaylistsView::new(
                        playlists,
                        profile_name,
                        player,
                        cx,
                    )
                }),
                cx,
            ))
        }
        AppView::Search { query, tab } => {
            let (query, tab) = (query.clone(), *tab);
            let entity = cx.new(|cx| search::SearchView::new(query, tab, player, scroll, cx));
            let mut page = mount(entity.clone(), cx);
            let replace_subscription =
                cx.subscribe(&entity, |layout, _, ViewReplaced(view), cx| {
                    layout.replace_current_view(view.clone(), cx);
                });
            page._subscription = Subscription::join(page._subscription, replace_subscription);
            Some(page)
        }
        AppView::LibraryViewAll(filter) => {
            let filter = *filter;
            Some(mount(
                cx.new(|cx| library_all::LibraryAllView::new(filter, None, player, scroll, cx)),
                cx,
            ))
        }
        AppView::PlaylistFolder(folder) => {
            let folder = folder.clone();
            Some(mount(
                cx.new(|cx| {
                    library_all::LibraryAllView::new(
                        crate::navigation::LibraryFilter::Playlists,
                        Some(folder),
                        player,
                        scroll,
                        cx,
                    )
                }),
                cx,
            ))
        }
        AppView::Home => Some(mount(cx.new(|cx| home::Home::new(player, scroll, cx)), cx)),
        _ => None,
    }
}

#[cfg(test)]
mod content_tests;
#[cfg(test)]
pub(crate) mod test_support;
#[cfg(test)]
mod tests;
