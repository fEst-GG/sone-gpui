mod buttons;
mod chrome;
mod colors;
mod commands;
mod compact;
mod full;
mod geometry;
mod layout;
mod narrow;
mod progress;
mod text;
mod view;
mod volume;
mod window;

use std::time::Duration;

use gpui_kit::*;

use crate::backend::AppState;
use crate::maximized_player::MaximizedPlayer;
use crate::playback::Player;
use geometry::{Geometry, DEFAULT_SIZE, PREFERENCE_KEY};
use window::MainLayout;

pub use geometry::MIN_SIZE;
pub(crate) use view::MiniView;

const SAVE_DELAY: Duration = Duration::from_millis(400);

pub struct MiniPlayer {
    player: Entity<Player>,
    view: Option<Entity<MiniView>>,
    main_layout: Option<MainLayout>,
    is_open: bool,
    geometry: Option<Geometry>,
    save_task: Option<Task<()>>,
}

struct GlobalMiniPlayer(Entity<MiniPlayer>);

impl Global for GlobalMiniPlayer {}

impl MiniPlayer {
    pub fn init(player: Entity<Player>, cx: &mut App) {
        let state = cx.new(|_| Self {
            player,
            view: None,
            main_layout: None,
            is_open: false,
            geometry: None,
            save_task: None,
        });
        cx.on_app_quit({
            let state = state.clone();
            move |cx| {
                state.update(cx, |this, cx| this.save_now(cx));
                async {}
            }
        })
        .detach();
        cx.set_global(GlobalMiniPlayer(state));
    }

    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<GlobalMiniPlayer>().0.clone()
    }

    pub fn try_global(cx: &App) -> Option<Entity<Self>> {
        cx.try_global::<GlobalMiniPlayer>()
            .map(|state| state.0.clone())
    }

    pub fn is_open(&self) -> bool {
        self.is_open
    }

    pub fn toggle(&mut self, cx: &mut Context<Self>) {
        match self.is_open {
            true => self.close(cx),
            false => self.open(cx),
        }
    }

    pub fn open(&mut self, cx: &mut Context<Self>) {
        let is_maximized = MaximizedPlayer::global(cx).read(cx).is_open();
        if self.is_open || is_maximized || self.player.read(cx).current_track().is_none() {
            return;
        }
        self.is_open = true;
        cx.defer(Self::sync_window);
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if !self.is_open {
            return;
        }
        self.is_open = false;
        cx.defer(Self::sync_window);
        cx.notify();
    }

    pub(crate) fn remember_bounds(window: &Window, cx: &mut App) {
        Self::global(cx).update(cx, |this, cx| {
            if this.view.is_some() {
                this.follow_window_bounds(window, cx);
            }
        });
    }

    fn remember(&mut self, geometry: Geometry, cx: &mut Context<Self>) {
        if self.geometry == Some(geometry) {
            return;
        }
        self.geometry = Some(geometry);
        let store = AppState::global(cx).collection.store().clone();
        self.save_task = Some(cx.spawn(async move |_, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            let value = geometry.to_value();
            let result = cx
                .background_spawn(async move { store.set_preference(PREFERENCE_KEY, &value) })
                .await;
            if let Err(e) = result {
                log::warn!("[miniplayer] the window geometry was not saved: {e}");
            }
        }));
    }

    fn save_now(&mut self, cx: &mut Context<Self>) {
        let Some(geometry) = self.geometry else {
            return;
        };
        self.save_task = None;
        let store = AppState::global(cx).collection.store();
        if let Err(e) = store.set_preference(PREFERENCE_KEY, &geometry.to_value()) {
            log::warn!("[miniplayer] the window geometry was not saved: {e}");
        }
    }

    fn resolve_size(&mut self, cx: &mut Context<Self>) -> Size<Pixels> {
        let saved = self.geometry.or_else(|| {
            let store = AppState::global(cx).collection.store();
            let value = store.preference(PREFERENCE_KEY).ok().flatten()?;
            Geometry::from_value(&value)
        });
        self.geometry = saved;
        match saved {
            Some(saved) => saved.size(),
            None => size(px(DEFAULT_SIZE.0), px(DEFAULT_SIZE.1)),
        }
    }
}

#[cfg(test)]
mod tests;
