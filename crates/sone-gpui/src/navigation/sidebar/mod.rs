mod class_change;
#[cfg(test)]
mod edge_tests;
mod height_change;
mod library;
mod shell_change;
mod size;
#[cfg(test)]
mod size_tests;
#[cfg(test)]
pub(crate) mod tests;
mod view;

use gpui_kit::*;

use super::{AppView, FeedUnseen, ViewSelected};
use crate::animation::{Curve, Transition};
use crate::backend::AppState;
use crate::collection::Library;
use crate::offline::Downloads;
use crate::pages::measure::MeasuredBounds;
use crate::playback::Player;
use crate::redraw::render_cached;
use crate::window_layout::{AdaptiveLayout, LayoutClass};
use class_change::HeldMode;
pub use library::{LibraryPanel, SizeRequest};
pub use shell_change::render_leaving_sidebar;
pub use size::SidebarMode;
use size::{default_width, WIDTH_DURATION};

pub struct Sidebar {
    current_view: AppView,
    is_collapsed: bool,
    is_fullscreen: bool,
    is_resizing: bool,
    layout: LayoutClass,
    is_cramped: bool,
    is_peeking: bool,
    open_width: f32,
    width: Transition,
    is_overlaid: bool,
    held_mode: Option<HeldMode>,
    nav_veil: Transition,
    panel_veil: Transition,
    nav_bounds: MeasuredBounds,
    _switch_task: Option<Task<()>>,
    _persist_task: Option<Task<()>>,
    feed_unseen: Entity<FeedUnseen>,
    _restore_task: Option<Task<()>>,
    panel: Entity<LibraryPanel>,
    _library_observation: Subscription,
    _downloads_observation: Subscription,
    _feed_observation: Subscription,
    _layout_observation: Subscription,
    _panel_subscriptions: [Subscription; 2],
}

impl EventEmitter<ViewSelected> for Sidebar {}

pub struct SidebarParts {
    pub slot: Div,
    pub overlay: Option<Div>,
}

const NAV_LABEL_VEIL_LEFT: f32 = 44.;

pub fn render_sidebar(sidebar: &Entity<Sidebar>, window: &Window, cx: &App) -> SidebarParts {
    let now = cx.background_executor().now();
    let state = sidebar.read(cx);
    let width = state.width;
    if width.is_running(now) || state.is_veiling(now) || state.held_mode.is_some() {
        window.request_animation_frame();
    }
    if !state.is_overlay_shown(now) {
        let slot = render_cached(sidebar.clone(), window)
            .w(px(width.value(now)))
            .h_full()
            .flex_shrink_0();
        return SidebarParts {
            slot,
            overlay: None,
        };
    }
    SidebarParts {
        slot: div().w(px(width.target())).h_full().flex_shrink_0(),
        overlay: Some(state.render_overlay(sidebar, now, window, cx)),
    }
}

impl Sidebar {
    pub fn new(current_view: AppView, player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        let library = Library::global(cx);
        let feed_unseen = FeedUnseen::global(cx);
        let user_id = AppState::global(cx).tidal_client.user_id();
        let adaptive_layout = AdaptiveLayout::global(cx);
        let panel = cx.new(|cx| {
            LibraryPanel::new(
                current_view.clone(),
                user_id,
                player,
                SidebarMode::Default,
                cx,
            )
        });
        let panel_subscriptions = [
            cx.subscribe(&panel, |_, _, ViewSelected(view), cx| {
                cx.emit(ViewSelected(view.clone()))
            }),
            cx.subscribe(&panel, |this, _, request: &SizeRequest, cx| match request {
                SizeRequest::Collapse => this.toggle_collapsed(cx),
                SizeRequest::Enlarge => this.toggle_enlarged(cx),
                SizeRequest::Fullscreen => this.toggle_fullscreen(cx),
            }),
        ];
        let mut sidebar = Self {
            current_view,
            is_collapsed: false,
            is_fullscreen: false,
            is_resizing: false,
            layout: adaptive_layout.read(cx).class(),
            is_cramped: adaptive_layout.read(cx).is_cramped(),
            is_peeking: false,
            open_width: default_width(),
            width: Transition::new(default_width(), WIDTH_DURATION, Curve::InOut),
            is_overlaid: false,
            held_mode: None,
            nav_veil: Transition::new(0., WIDTH_DURATION, Curve::Decelerate),
            panel_veil: Transition::new(0., WIDTH_DURATION, Curve::Decelerate),
            nav_bounds: MeasuredBounds::default(),
            _switch_task: None,
            _persist_task: None,
            feed_unseen: feed_unseen.clone(),
            _restore_task: None,
            panel,
            _library_observation: cx.observe(&library, |_, _, cx| cx.notify()),
            _downloads_observation: cx.observe(&Downloads::global(cx), |_, _, cx| cx.notify()),
            _feed_observation: cx.observe(&feed_unseen, |_, _, cx| cx.notify()),
            _layout_observation: cx.observe(&adaptive_layout, |this, layout, cx| {
                let (class, change, is_cramped, cramped_change) =
                    layout.read_with(cx, |layout, _| {
                        (
                            layout.class(),
                            layout.class_change(),
                            layout.is_cramped(),
                            layout.cramped_change(),
                        )
                    });
                this.set_layout(class, change, cx);
                this.set_cramped(is_cramped, cramped_change, cx)
            }),
            _panel_subscriptions: panel_subscriptions,
        };
        sidebar.sync_panel(cx);
        sidebar.restore_size(cx);
        sidebar
    }

    pub fn set_user_id(&mut self, user_id: u64, cx: &mut Context<Self>) {
        self.panel
            .update(cx, |panel, cx| panel.set_user_id(user_id, cx));
        self.feed_unseen
            .update(cx, |feed_unseen, cx| feed_unseen.load(user_id, cx));
        cx.notify();
    }

    pub fn set_current_view(&mut self, view: AppView, cx: &mut Context<Self>) {
        self.panel
            .update(cx, |panel, cx| panel.set_current_view(view.clone(), cx));
        let was_library_page = self.is_library_page();
        self.current_view = view;
        self.leave_fullscreen(cx);
        if was_library_page != self.is_library_page() {
            self.apply_mode(cx);
        }
        cx.notify();
    }

    pub fn panel(&self) -> &Entity<LibraryPanel> {
        &self.panel
    }

    fn navigate(&mut self, view: AppView, cx: &mut Context<Self>) {
        cx.emit(ViewSelected(view));
    }
}
