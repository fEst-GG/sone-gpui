mod album;
pub mod api;
pub mod banner;
mod card_row;
pub mod cards;
pub mod controls;
pub mod detail;
mod grid_section;
mod h_scroll;
mod home;
pub mod item;
pub mod json;
pub mod links;
pub mod loading;
pub mod measure;
mod media_card;
mod mix;
mod not_found;
pub mod page;
pub mod play;
pub mod profile_art;
mod sections;
pub mod text;

use gpui_kit::*;

use crate::navigation::{AppView, ViewSelected};
use crate::playback::Player;

pub use loading::CurrentUser;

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
    player: &Entity<Player>,
    scroll: &PageScroll,
    cx: &mut Context<crate::shell::Layout>,
) -> Option<Page> {
    let player = player.clone();
    let scroll = scroll.clone();
    match view {
        AppView::NotFound => Some(mount(cx.new(|_| not_found::NotFound), cx)),
        AppView::Album { album_id, title } => {
            let (album_id, title) = (*album_id, title.clone());
            Some(mount(
                cx.new(|cx| album::AlbumView::new(album_id, title, player, scroll, cx)),
                cx,
            ))
        }
        AppView::Mix { mix_id, info } => {
            let (mix_id, info) = (mix_id.clone(), info.clone());
            Some(mount(
                cx.new(|cx| mix::MixView::new(mix_id, info, player, cx)),
                cx,
            ))
        }
        AppView::Home => Some(mount(cx.new(|cx| home::Home::new(player, scroll, cx)), cx)),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
