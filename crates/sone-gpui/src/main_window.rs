use gpui_kit::*;

use crate::menu::MenuHost;
use crate::playback::Player;
use crate::shell::RootView;
use crate::tray::Tray;
use crate::window_chrome::TitleBarMode;

const DEFAULT_SIZE: (f32, f32) = (1200., 800.);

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
        if let Some(handle) = handle {
            let decorations = Self::resolve_decorations(title_bar_mode);
            handle
                .update(cx, |_, window, _| window.request_decorations(decorations))
                .ok();
        }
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

    pub fn is_open(cx: &App) -> bool {
        cx.try_global::<Self>()
            .is_some_and(|state| state.handle.is_some())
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
                title: Some("SONE".into()),
                ..Default::default()
            }),
            app_id: Some("sone-gpui".into()),
            ..Default::default()
        };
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
            }
            Err(e) => log::error!("the main window did not open: {e}"),
        }
    }

    pub(crate) fn prepare_close(window: &mut Window, cx: &mut App) {
        MenuHost::global(cx).update(cx, |host, cx| host.dismiss(window, cx));
        let state = cx.global_mut::<Self>();
        state.bounds = Some(window.window_bounds());
        state.handle = None;
    }
}

#[cfg(test)]
mod tests;
