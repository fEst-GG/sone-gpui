use std::time::Instant;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use super::cover_column::parse_vibrant_color;
use super::credits::CreditsView;
use super::lyrics::LyricsView;
use super::player_tab::PlayerTabView;
use super::queue::QueueView;
use super::state::{Drawer, DrawerTab};
use super::suggested::SuggestedView;
use crate::appearance::DerivedTheme;
use crate::navigation::ViewSelected;
use crate::pages::measure::{MeasuredSize, MeasuredWidth};
use crate::pages::CurrentUser;
use crate::playback::Player;
use crate::window_layout::AdaptiveLayout;

pub const PLAYER_BAR_HEIGHT: f32 = 90.;
const BACKDROP_ALPHA: f32 = 0.8;
const GRADIENT_ALPHA: f32 = 0.28;
const GRADIENT_END: f32 = 0.9;

pub struct DrawerView {
    pub(super) player: Entity<Player>,
    pub(super) drawer: Entity<Drawer>,
    pub(super) column: MeasuredSize,
    pub(super) tab_row: MeasuredWidth,
    pub(super) labeled_tabs: MeasuredWidth,
    tab_content: Option<(DrawerTab, AnyView, Subscription)>,
    pub(super) is_mobile: bool,
    _drawer_observation: Subscription,
    _player_observation: Subscription,
    _user_observation: Subscription,
    _layout_observation: Subscription,
}

impl EventEmitter<ViewSelected> for DrawerView {}

impl DrawerView {
    pub fn new(player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        let drawer = Drawer::global(cx);
        let layout = AdaptiveLayout::global(cx);
        Self {
            is_mobile: layout.read(cx).class().uses_mobile_shell(),
            _layout_observation: cx.observe(&layout, |this, layout, cx| {
                let is_mobile = layout.read(cx).class().uses_mobile_shell();
                if this.is_mobile != is_mobile {
                    this.is_mobile = is_mobile;
                    this.labeled_tabs = MeasuredWidth::default();
                    if !is_mobile {
                        this.drawer
                            .update(cx, |drawer, cx| drawer.leave_now_playing(cx));
                    }
                    cx.notify();
                }
            }),
            _drawer_observation: cx.observe(&drawer, |_, _, cx| cx.notify()),
            _player_observation: cx.observe(&player, |_, _, cx| cx.notify()),
            _user_observation: cx.observe_global::<CurrentUser>(|_, cx| cx.notify()),
            player,
            drawer,
            column: MeasuredSize::default(),
            tab_row: MeasuredWidth::default(),
            labeled_tabs: MeasuredWidth::default(),
            tab_content: None,
        }
    }
}

impl Render for DrawerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(test)]
        crate::redraw::record_render(cx);
        let theme = *DerivedTheme::global(cx);
        let now = Instant::now();
        let drawer = self.drawer.read(cx);
        let track = self.player.read(cx).current_track().cloned();
        let Some(track) = track.filter(|_| drawer.is_shown(now)) else {
            self.tab_content = None;
            return div().into_any_element();
        };
        if drawer.is_animating(now) {
            window.request_animation_frame();
        }
        let tab = drawer.tab();
        let slide = drawer.slide_progress(now);
        let backdrop_alpha = drawer.backdrop_opacity(now) * BACKDROP_ALPHA;
        self.mount_tab(tab, cx);
        div()
            .id("now-playing-drawer")
            .debug_selector(|| "now-playing-drawer".to_string())
            .relative()
            .size_full()
            .overflow_hidden()
            .occlude()
            .child(
                div()
                    .id("drawer-backdrop")
                    .absolute()
                    .inset_0()
                    .bg(rgba(0x000000ff).alpha(backdrop_alpha))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.drawer.update(cx, |drawer, cx| drawer.close(cx));
                    })),
            )
            .child(self.render_panel(&track, slide, &theme, cx))
            .into_any_element()
    }
}

impl DrawerView {
    fn mount_tab(&mut self, tab: DrawerTab, cx: &mut Context<Self>) {
        if self
            .tab_content
            .as_ref()
            .is_some_and(|(mounted, ..)| *mounted == tab)
        {
            return;
        }
        let player = self.player.clone();
        self.tab_content = match tab {
            DrawerTab::NowPlaying => {
                let view = cx.new(|cx| PlayerTabView::new(player, cx));
                Some((tab, view.clone().into(), self.forward_selection(&view, cx)))
            }
            DrawerTab::Queue => {
                let view = cx.new(|cx| QueueView::new(player, cx));
                Some((tab, view.clone().into(), self.forward_selection(&view, cx)))
            }
            DrawerTab::Suggested => {
                let view = cx.new(|cx| SuggestedView::new(player, cx));
                Some((tab, view.clone().into(), self.forward_selection(&view, cx)))
            }
            DrawerTab::Credits => {
                let view = cx.new(|cx| CreditsView::new(player, cx));
                Some((tab, view.clone().into(), self.forward_selection(&view, cx)))
            }
            DrawerTab::Lyrics => {
                let view = cx.new(|cx| LyricsView::new(player, cx));
                Some((tab, view.clone().into(), self.forward_selection(&view, cx)))
            }
        };
    }

    fn forward_selection<V: EventEmitter<ViewSelected>>(
        &self,
        view: &Entity<V>,
        cx: &mut Context<Self>,
    ) -> Subscription {
        cx.subscribe(view, |_, _, event: &ViewSelected, cx| {
            let ViewSelected(view) = event;
            cx.emit(ViewSelected(view.clone()));
        })
    }

    fn render_tab_content(&self) -> impl IntoElement {
        div()
            .flex_1()
            .relative()
            .overflow_hidden()
            .children(self.tab_content.as_ref().map(|(_, view, _)| view.clone()))
    }

    fn render_panel(
        &self,
        track: &TidalTrack,
        slide: f32,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let tint = track
            .album
            .as_ref()
            .and_then(|album| album.vibrant_color.as_deref())
            .and_then(parse_vibrant_color);
        div()
            .id("drawer-panel")
            .debug_selector(|| "drawer-panel".to_string())
            .absolute()
            .top(relative(1. - slide))
            .left_0()
            .size_full()
            .flex()
            .bg(theme.bg_base)
            .occlude()
            .when_some(tint, |this, tint| {
                this.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .w_full()
                        .h(relative(1.))
                        .child(div().w_full().h(relative(GRADIENT_END)).bg(linear_gradient(
                            180.,
                            linear_color_stop(tint.alpha(GRADIENT_ALPHA), 0.),
                            linear_color_stop(tint.alpha(0.), 1.),
                        ))),
                )
            })
            .when(!self.is_mobile, |this| {
                this.child(self.render_cover_column(track, theme))
            })
            .child(
                div()
                    .relative()
                    .w(relative(match self.is_mobile {
                        true => 1.,
                        false => 0.55,
                    }))
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .border_l_1()
                    .border_color(theme.border_subtle)
                    .child(self.render_tab_bar(theme, cx))
                    .child(self.render_tab_content()),
            )
    }
}
