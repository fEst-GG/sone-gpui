mod library;
#[cfg(test)]
mod tests;
mod view;

use std::time::Duration;

use gpui_kit::*;

use serde_json::json;

use super::{AppView, FeedUnseen, ViewSelected};
use crate::appearance::ease_in_out;
use crate::backend::AppState;
use crate::collection::Library;
use crate::now_playing::Transition;
use crate::offline::Downloads;
use crate::redraw::render_cached;
pub use library::{CollapseRequested, LibraryPanel};

pub struct Sidebar {
    current_view: AppView,
    is_collapsed: bool,
    width: Transition,
    feed_unseen: Entity<FeedUnseen>,
    _restore_task: Option<Task<()>>,
    panel: Entity<LibraryPanel>,
    _library_observation: Subscription,
    _downloads_observation: Subscription,
    _feed_observation: Subscription,
    _panel_subscriptions: [Subscription; 2],
}

const COLLAPSED_PREFERENCE: &str = "sidebar-collapsed";
const EXPANDED_WIDTH: f32 = 280.;
const COLLAPSED_WIDTH: f32 = 60.;
const WIDTH_DURATION: Duration = Duration::from_millis(300);

impl EventEmitter<ViewSelected> for Sidebar {}

fn resolve_width(is_collapsed: bool) -> f32 {
    match is_collapsed {
        true => COLLAPSED_WIDTH,
        false => EXPANDED_WIDTH,
    }
}

pub fn render_sidebar(sidebar: &Entity<Sidebar>, window: &Window, cx: &App) -> Div {
    let now = cx.background_executor().now();
    let width = sidebar.read(cx).width;
    if width.is_running(now) {
        window.request_animation_frame();
    }
    render_cached(sidebar.clone(), window)
        .w(px(width.value(now)))
        .h_full()
        .flex_shrink_0()
}

impl Sidebar {
    pub fn new(current_view: AppView, cx: &mut Context<Self>) -> Self {
        let library = Library::global(cx);
        let feed_unseen = FeedUnseen::global(cx);
        let user_id = AppState::global(cx).tidal_client.user_id();
        let panel = cx.new(|cx| LibraryPanel::new(current_view.clone(), user_id, false, cx));
        let panel_subscriptions = [
            cx.subscribe(&panel, |_, _, ViewSelected(view), cx| {
                cx.emit(ViewSelected(view.clone()))
            }),
            cx.subscribe(&panel, |this, _, _: &CollapseRequested, cx| {
                this.toggle_collapsed(cx)
            }),
        ];
        let mut sidebar = Self {
            current_view,
            is_collapsed: false,
            width: Transition::new(EXPANDED_WIDTH, WIDTH_DURATION, ease_in_out),
            feed_unseen: feed_unseen.clone(),
            _restore_task: None,
            panel,
            _library_observation: cx.observe(&library, |_, _, cx| cx.notify()),
            _downloads_observation: cx.observe(&Downloads::global(cx), |_, _, cx| cx.notify()),
            _feed_observation: cx.observe(&feed_unseen, |_, _, cx| cx.notify()),
            _panel_subscriptions: panel_subscriptions,
        };
        sidebar.restore_collapsed(cx);
        sidebar
    }

    fn restore_collapsed(&mut self, cx: &mut Context<Self>) {
        let collection = Library::global(cx).read(cx).collection().clone();
        let read_task = cx
            .background_executor()
            .spawn(async move { collection.store().preference(COLLAPSED_PREFERENCE) });
        self._restore_task = Some(cx.spawn(async move |this, cx| {
            let result = read_task.await;
            this.update(cx, |this, cx| match result {
                Ok(value) => {
                    this.is_collapsed = value.and_then(|value| value.as_bool()).unwrap_or(false);
                    let is_collapsed = this.is_collapsed;
                    this.panel
                        .update(cx, |panel, cx| panel.set_collapsed(is_collapsed, cx));
                    let width = resolve_width(this.is_collapsed);
                    this.width = Transition::new(width, WIDTH_DURATION, ease_in_out);
                    cx.notify();
                }
                Err(e) => log::warn!("[sidebar] {e}"),
            })
            .ok();
        }));
    }

    fn animate_width(&mut self, cx: &App) {
        let width = resolve_width(self.is_collapsed);
        match cx.reduce_motion() {
            true => self.width = Transition::new(width, WIDTH_DURATION, ease_in_out),
            false => self.width.retarget(width, cx.background_executor().now()),
        }
    }

    fn toggle_collapsed(&mut self, cx: &mut Context<Self>) {
        self.is_collapsed = !self.is_collapsed;
        let is_collapsed = self.is_collapsed;
        self.panel
            .update(cx, |panel, cx| panel.set_collapsed(is_collapsed, cx));
        self.animate_width(cx);
        let collection = Library::global(cx).read(cx).collection().clone();
        let is_collapsed = self.is_collapsed;
        cx.background_executor()
            .spawn(async move {
                if let Err(e) = collection
                    .store()
                    .set_preference(COLLAPSED_PREFERENCE, &json!(is_collapsed))
                {
                    log::warn!("[sidebar] {e}");
                }
            })
            .detach();
        cx.notify();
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
        self.current_view = view;
        cx.notify();
    }

    #[cfg(test)]
    pub fn panel(&self) -> &Entity<LibraryPanel> {
        &self.panel
    }

    fn navigate(&mut self, view: AppView, cx: &mut Context<Self>) {
        cx.emit(ViewSelected(view));
    }
}
