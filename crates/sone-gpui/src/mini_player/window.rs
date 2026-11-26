use gpui_kit::base::Root;
use gpui_kit::*;

use super::geometry::Geometry;
use super::view::MiniView;
use super::MiniPlayer;
use crate::main_window::MainWindow;
use crate::menu::MenuHost;

const WINDOW_TITLE: &str = "SONE Miniplayer";

pub(super) struct MainLayout {
    size: Size<Pixels>,
    focus: Option<FocusHandle>,
}

impl MiniPlayer {
    pub(crate) fn sync_window(cx: &mut App) {
        let Some(handle) = MainWindow::handle(cx) else {
            return;
        };
        let Some(state) = Self::try_global(cx) else {
            return;
        };
        handle
            .update(cx, |_, window, cx| {
                state.update(cx, |this, cx| this.sync_layout(window, cx))
            })
            .ok();
    }

    pub(crate) fn adapt_window_options(options: WindowOptions, cx: &mut App) -> WindowOptions {
        let size = Self::try_global(cx).and_then(|state| {
            state.update(cx, |this, cx| this.is_open.then(|| this.resolve_size(cx)))
        });
        let Some(size) = size else {
            return options;
        };
        WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size, cx)),
            titlebar: Some(TitlebarOptions {
                title: Some(WINDOW_TITLE.into()),
                ..Default::default()
            }),
            window_background: WindowBackgroundAppearance::Transparent,
            window_decorations: Some(WindowDecorations::Client),
            ..options
        }
    }

    pub(crate) fn detach(cx: &mut App) -> Option<Size<Pixels>> {
        Self::try_global(cx)?.update(cx, |this, cx| {
            if this.view.take().is_some() {
                if let Some(root_view) = MainWindow::view(cx) {
                    root_view.update(cx, |root_view, cx| root_view.set_mini_view(None, cx));
                }
            }
            this.main_layout.as_ref().map(|layout| layout.size)
        })
    }

    pub(super) fn follow_window_bounds(&mut self, window: &Window, cx: &mut Context<Self>) {
        if let Some(geometry) = read_user_geometry(window) {
            self.remember(geometry, cx);
        }
    }

    fn sync_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match (self.is_open, self.view.is_some()) {
            (true, false) => self.show_layout(window, cx),
            (false, true) => self.hide_layout(window, cx),
            _ => {}
        }
        if !self.is_open {
            self.restore_main_layout(window, cx);
        }
    }

    fn show_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root_view) = MainWindow::view(cx) else {
            return;
        };
        let menu_host = MenuHost::global(cx);
        if menu_host.read(cx).is_open() {
            menu_host.update(cx, |host, cx| host.close(window, cx));
        }
        let size = self.resolve_size(cx);
        if self.main_layout.is_none() {
            self.main_layout = Some(MainLayout {
                size: window.window_bounds().get_bounds().size,
                focus: window.focused(cx),
            });
        }
        window.resize(size);
        window.set_window_title(WINDOW_TITLE);
        window.set_background_appearance(WindowBackgroundAppearance::Transparent);
        window.request_decorations(WindowDecorations::Client);
        Root::update(window, cx, |root, _, _| {
            root.style().background = Some(transparent_black().into());
        });
        let player = self.player.clone();
        let view = cx.new(|cx| MiniView::new(player, window, cx));
        root_view.update(cx, |root_view, cx| {
            root_view.set_mini_view(Some(view.clone().into()), cx)
        });
        self.view = Some(view);
    }

    fn hide_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.view = None;
        if let Some(root_view) = MainWindow::view(cx) {
            root_view.update(cx, |root_view, cx| root_view.set_mini_view(None, cx));
        }
        Root::update(window, cx, |root, _, _| root.style().background = None);
        MainWindow::restore_chrome(window, cx);
        if let Some(layout) = &self.main_layout {
            window.resize(layout.size);
        }
    }

    fn restore_main_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(layout) = self.main_layout.take() else {
            return;
        };
        if let Some(focus) = layout.focus {
            window.focus(&focus, cx);
        }
    }
}

pub(super) fn read_user_geometry(window: &Window) -> Option<Geometry> {
    let is_tiled = matches!(
        window.window_decorations(),
        Decorations::Client { tiling } if tiling.is_tiled()
    );
    if is_tiled || window.is_maximized() || window.is_fullscreen() {
        return None;
    }
    Some(Geometry::from_bounds(window.window_bounds().get_bounds()))
}
