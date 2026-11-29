mod mini_bar;
pub(super) mod scene;
mod tab_bar;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::class_scene::enter_from_below;
use super::Layout;
use crate::appearance::DerivedTheme;
use crate::collection::Library;
use crate::header::SearchBar;
use crate::icon_button::{IconButton, IconTone};
use crate::navigation::{render_sidebar, AppView, FeedUnseen};
use crate::now_playing::Drawer;
use crate::offline::{render_mobile_status, Downloads};
use crate::playback::Player;
use crate::privileges::{OtherDevice, OTHER_DEVICE_BAR_HEIGHT};
use crate::redraw::render_cached;
use crate::window_layout::{AdaptiveLayout, ClassScene};
use mini_bar::{MiniBar, MINI_BAR_HEIGHT};
use scene::{MINI_BAR_ENTER_SEGMENT, MINI_BAR_SLIDE, TAB_BAR_ENTER_SEGMENT};
use tab_bar::{NavigationTab, TabBar, TAB_BAR_HEIGHT};

pub struct MobileShell {
    mini_bar: Entity<MiniBar>,
    has_track: bool,
    _observations: [Subscription; 6],
}

impl MobileShell {
    pub fn new(player: &Entity<Player>, cx: &mut Context<Layout>) -> Self {
        let (layout, feed_unseen) = (AdaptiveLayout::global(cx), FeedUnseen::global(cx));
        Self {
            mini_bar: cx.new(|cx| MiniBar::new(player.clone(), cx)),
            has_track: player.read(cx).current_track().is_some(),
            _observations: [
                cx.observe(&layout, |_, _, cx| cx.notify()),
                cx.observe(&feed_unseen, |_, _, cx| cx.notify()),
                cx.observe(&Downloads::global(cx), |_, _, cx| cx.notify()),
                cx.observe(&Library::global(cx), |_, _, cx| cx.notify()),
                cx.observe(&Drawer::global(cx), |_, _, cx| cx.notify()),
                cx.observe(player, |this, player, cx| {
                    let has_track = player.read(cx).current_track().is_some();
                    if this.mobile.has_track != has_track {
                        this.mobile.has_track = has_track;
                        cx.notify();
                    }
                }),
            ],
        }
    }
}

impl Layout {
    pub(super) fn render_mobile_actions(
        &self,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.history.current() != &AppView::Home {
            return div().into_any_element();
        }
        let has_unseen = FeedUnseen::global(cx).read(cx).has_unseen();
        IconButton::new("header-updates", "icons/bell.svg")
            .tone(IconTone::Muted)
            .icon_size(20.)
            .size(32.)
            .hover_fill()
            .tooltip("Updates")
            .when(has_unseen, |this| {
                this.child(
                    div()
                        .debug_selector(|| "feed-unseen-dot".into())
                        .absolute()
                        .top(px(2.))
                        .right(px(2.))
                        .size(px(10.))
                        .rounded_full()
                        .border_2()
                        .border_color(theme.bg_base)
                        .bg(theme.accent),
                )
            })
            .on_click(cx.listener(|this, _, _, cx| this.navigate(AppView::Feed, cx)))
            .into_any_element()
    }

    pub(super) fn render_mobile(
        &self,
        header: Div,
        search_bar: Entity<SearchBar>,
        scene: Option<&ClassScene>,
        theme: &DerivedTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Div, f32) {
        let current_view = self.history.current();
        let is_search = matches!(current_view, AppView::Search { .. });
        let page = match current_view {
            AppView::Library => render_cached(self.sidebar.read(cx).panel().clone(), window),
            _ => render_cached(self.page_area.clone(), window),
        };
        let active_tab = NavigationTab::for_history(self.history.visited_views());
        let has_other_device = OtherDevice::global(cx).read(cx).session().is_some();
        let has_mini_bar = self.mobile.has_track && !Drawer::global(cx).read(cx).is_open();
        let now = cx.background_executor().now();
        let sidebar_slot = self
            .sidebar
            .read(cx)
            .is_visible(now)
            .then(|| render_sidebar(&self.sidebar, window, cx));
        let body = div()
            .flex_1()
            .min_h_0()
            .flex()
            .children(sidebar_slot)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(header)
                    .when(is_search, |this| {
                        this.child(div().flex_shrink_0().px_6().pb_2().child(search_bar))
                    })
                    .child(page.flex_1().min_h_0())
                    .children(render_mobile_status(theme, cx)),
            );
        let layout = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.bg_base)
            .text_color(theme.text_primary)
            .overflow_hidden()
            .child(body)
            .when(has_other_device, |this| {
                this.child(
                    render_cached(self.other_device_bar.clone(), window)
                        .w_full()
                        .h(px(OTHER_DEVICE_BAR_HEIGHT))
                        .flex_shrink_0(),
                )
            })
            .when(has_mini_bar, |this| {
                this.child(enter_from_below(
                    scene,
                    MINI_BAR_ENTER_SEGMENT,
                    MINI_BAR_SLIDE,
                    render_cached(self.mobile.mini_bar.clone(), window)
                        .w_full()
                        .h(px(MINI_BAR_HEIGHT))
                        .flex_shrink_0(),
                ))
            })
            .child(enter_from_below(
                scene,
                TAB_BAR_ENTER_SEGMENT,
                TAB_BAR_HEIGHT,
                TabBar::new(active_tab).on_select(
                    cx.listener(|this, tab, window, cx| this.select_tab(*tab, window, cx)),
                ),
            ));
        let bar_height = f32::from(has_other_device) * OTHER_DEVICE_BAR_HEIGHT;
        (layout, TAB_BAR_HEIGHT + bar_height)
    }

    fn select_tab(&mut self, tab: NavigationTab, window: &mut Window, cx: &mut Context<Self>) {
        match tab {
            NavigationTab::Home => self.navigate(AppView::Home, cx),
            NavigationTab::Explore => self.navigate(AppView::Explore, cx),
            NavigationTab::Library => self.navigate(AppView::Library, cx),
            NavigationTab::Search => self.open_search(window, cx),
        }
    }

    pub(super) fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.history.current() {
            AppView::Search { .. } => self.close_player_overlays(cx),
            _ => self.navigate(
                AppView::Search {
                    query: String::new(),
                    tab: None,
                },
                cx,
            ),
        }
        let search_bar = self.ensure_search_bar(window, cx);
        search_bar.update(cx, |search_bar, cx| search_bar.focus_input(window, cx));
    }
}
