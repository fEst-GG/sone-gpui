use gpui_kit::*;

use crate::idle_inhibition::IdleInhibition;
use crate::menu::MenuHost;
use crate::mini_player::{MiniPlayer, MIN_SIZE};
use crate::playback::Player;
use crate::shell::RootView;
use crate::tray::Tray;
use crate::video::VideoPlayer;
use crate::window_chrome::TitleBarMode;

const DEFAULT_SIZE: (f32, f32) = (1200., 800.);
const WINDOW_TITLE: &str = "SONE";

pub struct MainWindow {
    player: Entity<Player>,
    title_bar_mode: TitleBarMode,
    is_signed_in: bool,
    view: Option<Entity<RootView>>,
    handle: Option<AnyWindowHandle>,
    bounds: Option<WindowBounds>,
}

impl Global for MainWindow {}

impl MainWindow {
    pub fn init(
        player: Entity<Player>,
        title_bar_mode: TitleBarMode,
        is_signed_in: bool,
        cx: &mut App,
    ) {
        cx.set_global(Self {
            player,
            title_bar_mode,
            is_signed_in,
            view: None,
            handle: None,
            bounds: None,
        });
    }

    fn resolve_decorations(title_bar_mode: TitleBarMode) -> WindowDecorations {
        match title_bar_mode {
            TitleBarMode::Native => WindowDecorations::Server,
            _ => WindowDecorations::Client,
        }
    }

    pub fn title_bar_mode(cx: &App) -> TitleBarMode {
        cx.try_global::<Self>()
            .map_or(TitleBarMode::Custom, |state| state.title_bar_mode)
    }

    pub fn apply_title_bar_mode(title_bar_mode: TitleBarMode, cx: &mut App) {
        let state = cx.global_mut::<Self>();
        state.title_bar_mode = title_bar_mode;
        let (handle, view) = (state.handle, state.view.clone());
        if let Some(view) = view {
            view.update(cx, |root, cx| root.set_title_bar_mode(title_bar_mode, cx));
        }
        let is_mini_open = MiniPlayer::try_global(cx).is_some_and(|mini| mini.read(cx).is_open());
        if let Some(handle) = handle.filter(|_| !is_mini_open) {
            let decorations = Self::resolve_decorations(title_bar_mode);
            handle
                .update(cx, |_, window, _| window.request_decorations(decorations))
                .ok();
        }
    }

    pub fn show_main_layout(cx: &mut App) {
        MiniPlayer::global(cx).update(cx, |mini, cx| mini.close(cx));
        Self::show(cx);
    }

    pub fn show(cx: &mut App) {
        let handle = cx.global::<Self>().handle;
        let is_open = handle.is_some_and(|handle| {
            cx.update_window(handle, |_, window, _| window.activate_window())
                .is_ok()
        });
        if !is_open {
            Self::open(cx);
        }
    }

    pub(crate) fn handle(cx: &App) -> Option<AnyWindowHandle> {
        cx.try_global::<Self>().and_then(|state| state.handle)
    }

    pub(crate) fn view(cx: &App) -> Option<Entity<RootView>> {
        cx.try_global::<Self>().and_then(|state| state.view.clone())
    }

    pub(crate) fn restore_chrome(window: &mut Window, cx: &App) {
        window.set_window_title(WINDOW_TITLE);
        window.set_background_appearance(WindowBackgroundAppearance::Opaque);
        window.request_decorations(Self::resolve_decorations(Self::title_bar_mode(cx)));
    }

    pub fn close(window: &mut Window, cx: &mut App) {
        Self::prepare_close(window, cx);
        match Tray::keeps_app_alive(cx) {
            true => window.remove_window(),
            false => cx.quit(),
        }
    }

    fn open(cx: &mut App) {
        let state = cx.global::<Self>();
        let (player, title_bar_mode, is_signed_in) = (
            state.player.clone(),
            state.title_bar_mode,
            state.is_signed_in,
        );
        let view = state.view.clone();
        let decorations = Self::resolve_decorations(title_bar_mode);
        let bounds = match state.bounds {
            Some(bounds) => bounds,
            None => {
                let (width, height) = DEFAULT_SIZE;
                WindowBounds::centered(None, size(px(width), px(height)), cx)
            }
        };
        let options = WindowOptions {
            window_decorations: Some(decorations),
            window_bounds: Some(bounds),
            titlebar: Some(TitlebarOptions {
                title: Some(WINDOW_TITLE.into()),
                ..Default::default()
            }),
            window_min_size: Some(size(px(MIN_SIZE.0), px(MIN_SIZE.1))),
            app_id: Some("io.github.fEst-GG.sone".into()),
            ..Default::default()
        };
        let options = MiniPlayer::adapt_window_options(options, cx);
        let window_result = crate::appearance::open_window(options, cx, move |window, cx| {
            window.on_window_should_close(cx, |window, cx| {
                Self::prepare_close(window, cx);
                true
            });
            match view {
                Some(view) => {
                    MenuHost::global(cx).update(cx, |host, cx| host.dismiss(window, cx));
                    view.update(cx, |view, cx| view.attach_window(window, cx));
                    view
                }
                None => {
                    cx.new(|cx| RootView::new(is_signed_in, title_bar_mode, player, window, cx))
                }
            }
        });
        match window_result {
            Ok((handle, view)) => {
                let state = cx.global_mut::<Self>();
                state.handle = Some(handle);
                state.view = Some(view);
                MiniPlayer::sync_window(cx);
                IdleInhibition::attach_surface(cx);
            }
            Err(e) => log::error!("the main window did not open: {e}"),
        }
    }

    pub(crate) fn prepare_close(window: &mut Window, cx: &mut App) {
        IdleInhibition::release_surface(cx);
        MenuHost::global(cx).update(cx, |host, cx| host.dismiss(window, cx));
        if let Some(video) = VideoPlayer::try_global(cx) {
            video.update(cx, |video, cx| video.pause(cx));
        }
        let bounds = window.window_bounds();
        let bounds = match MiniPlayer::detach(cx) {
            Some(size) => WindowBounds::Windowed(Bounds {
                size,
                ..bounds.get_bounds()
            }),
            None => bounds,
        };
        let state = cx.global_mut::<Self>();
        state.bounds = Some(bounds);
        state.handle = None;
    }
}

#[cfg(test)]
mod tests;
