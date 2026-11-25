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

use std::time::Duration;

use gpui_kit::*;

use crate::backend::AppState;
use crate::main_window::MainWindow;
use crate::maximized_player::MaximizedPlayer;
use crate::playback::Player;
use geometry::{Geometry, MIN_SIZE, PREFERENCE_KEY};
use view::MiniView;

const WINDOW_TITLE: &str = "SONE Miniplayer";
const SAVE_DELAY: Duration = Duration::from_millis(400);

pub struct MiniPlayer {
    player: Entity<Player>,
    handle: Option<AnyWindowHandle>,
    is_open: bool,
    is_suspended: bool,
    geometry: Option<Geometry>,
    save_task: Option<Task<()>>,
    _subscriptions: [Subscription; 2],
}

struct GlobalMiniPlayer(Entity<MiniPlayer>);

impl Global for GlobalMiniPlayer {}

impl MiniPlayer {
    pub fn init(player: Entity<Player>, cx: &mut App) {
        let maximized = MaximizedPlayer::global(cx);
        let state = cx.new(|cx| Self {
            _subscriptions: [
                cx.observe(&player, |this: &mut Self, _, cx| this.follow_player(cx)),
                cx.observe(&maximized, |this: &mut Self, maximized, cx| {
                    let is_maximized = maximized.read(cx).is_open();
                    this.follow_maximized(is_maximized, cx);
                }),
            ],
            player,
            handle: None,
            is_open: false,
            is_suspended: false,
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
        if self.is_open || self.player.read(cx).current_track().is_none() {
            return;
        }
        self.is_open = true;
        if !self.is_suspended {
            self.open_window(cx);
        }
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if !self.is_open {
            return;
        }
        self.is_open = false;
        self.close_window(cx);
        cx.notify();
    }

    pub(crate) fn close_from_window(window: &mut Window, cx: &mut App) {
        Self::forget_window(window, cx);
        window.remove_window();
    }

    fn forget_window(window: &Window, cx: &mut App) {
        let state = Self::global(cx);
        let geometry = Geometry::from_bounds(window.window_bounds().get_bounds());
        state.update(cx, |this, cx| {
            this.handle = None;
            this.is_open = false;
            this.remember(geometry, cx);
            cx.notify();
        });
    }

    pub(crate) fn remember_bounds(window: &Window, cx: &mut App) {
        let geometry = Geometry::from_bounds(window.window_bounds().get_bounds());
        Self::global(cx).update(cx, |this, cx| this.remember(geometry, cx));
    }

    fn follow_player(&mut self, cx: &mut Context<Self>) {
        let has_track = self.player.read(cx).current_track().is_some();
        if self.is_open && !has_track && MainWindow::is_open(cx) {
            self.close(cx);
        }
    }

    fn follow_maximized(&mut self, is_maximized: bool, cx: &mut Context<Self>) {
        if is_maximized == self.is_suspended {
            return;
        }
        self.is_suspended = is_maximized;
        match (is_maximized, self.is_open) {
            (true, _) => self.close_window(cx),
            (false, true) => self.open_window(cx),
            (false, false) => {}
        }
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
        let live = self.handle.and_then(|handle| {
            handle
                .update(cx, |_, window, _| window.window_bounds().get_bounds())
                .ok()
        });
        let Some(geometry) = live.map(Geometry::from_bounds).or(self.geometry) else {
            return;
        };
        self.save_task = None;
        let store = AppState::global(cx).collection.store();
        if let Err(e) = store.set_preference(PREFERENCE_KEY, &geometry.to_value()) {
            log::warn!("[miniplayer] the window geometry was not saved: {e}");
        }
    }

    fn close_window(&mut self, cx: &mut Context<Self>) {
        let Some(handle) = self.handle.take() else {
            return;
        };
        let bounds = handle
            .update(cx, |_, window, _| {
                let bounds = window.window_bounds().get_bounds();
                window.remove_window();
                bounds
            })
            .ok();
        if let Some(bounds) = bounds {
            self.remember(Geometry::from_bounds(bounds), cx);
        }
    }

    fn open_window(&mut self, cx: &mut Context<Self>) {
        let bounds = self.resolve_bounds(cx);
        let player = self.player.clone();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some(WINDOW_TITLE.into()),
                ..Default::default()
            }),
            kind: WindowKind::Floating,
            window_background: WindowBackgroundAppearance::Transparent,
            window_decorations: Some(WindowDecorations::Client),
            window_min_size: Some(size(px(MIN_SIZE.0), px(MIN_SIZE.1))),
            is_minimizable: false,
            app_id: Some("sone-gpui".into()),
            ..Default::default()
        };
        let result = cx.open_window(options, move |window, cx| {
            window.on_window_should_close(cx, |window, cx| {
                Self::forget_window(window, cx);
                true
            });
            let view = cx.new(|cx| MiniView::new(player, window, cx));
            cx.new(|cx| {
                let mut root = crate::appearance::new_root(view, window, cx);
                root.style().background = Some(transparent_black().into());
                root
            })
        });
        match result {
            Ok(handle) => self.handle = Some(handle.into()),
            Err(e) => {
                log::error!("the miniplayer did not open: {e}");
                self.is_open = false;
                cx.notify();
            }
        }
    }

    fn resolve_bounds(&mut self, cx: &mut Context<Self>) -> Bounds<Pixels> {
        let displays: Vec<_> = cx
            .displays()
            .iter()
            .map(|display| display.bounds())
            .collect();
        let primary = cx
            .primary_display()
            .map(|display| display.bounds())
            .unwrap_or_else(|| Bounds {
                origin: point(px(0.), px(0.)),
                size: size(px(1920.), px(1080.)),
            });
        let saved = self.geometry.or_else(|| {
            let store = AppState::global(cx).collection.store();
            let value = store.preference(PREFERENCE_KEY).ok().flatten()?;
            Geometry::from_value(&value)
        });
        let geometry = match saved {
            Some(saved) if saved.is_visible_on(&displays) => saved,
            Some(saved) => saved.moved_to_corner_of(primary),
            None => Geometry::default_in(primary),
        };
        self.geometry = saved;
        geometry.bounds()
    }
}

#[cfg(test)]
mod tests;
