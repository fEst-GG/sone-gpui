use std::time::Instant;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use super::cover_column::parse_vibrant_color;
use super::state::Drawer;
use crate::appearance::DerivedTheme;
use crate::navigation::ViewSelected;
use crate::pages::measure::MeasuredSize;
use crate::playback::Player;

pub const PLAYER_BAR_HEIGHT: f32 = 90.;
const BACKDROP_ALPHA: f32 = 0.8;
const GRADIENT_ALPHA: f32 = 0.28;
const GRADIENT_END: f32 = 0.9;

pub struct DrawerView {
    pub(super) player: Entity<Player>,
    pub(super) drawer: Entity<Drawer>,
    pub(super) column: MeasuredSize,
    _drawer_observation: Subscription,
    _player_observation: Subscription,
}

impl EventEmitter<ViewSelected> for DrawerView {}

impl DrawerView {
    pub fn new(player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        let drawer = Drawer::global(cx);
        Self {
            _drawer_observation: cx.observe(&drawer, |_, _, cx| cx.notify()),
            _player_observation: cx.observe(&player, |_, _, cx| cx.notify()),
            player,
            drawer,
            column: MeasuredSize::default(),
        }
    }
}

impl Render for DrawerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let now = Instant::now();
        let drawer = self.drawer.read(cx);
        let track = self.player.read(cx).current_track().cloned();
        let Some(track) = track.filter(|_| drawer.is_shown(now)) else {
            return div().into_any_element();
        };
        if drawer.is_animating(now) {
            window.request_animation_frame();
        }
        let slide = drawer.slide_progress(now);
        let backdrop_alpha = drawer.backdrop_opacity(now) * BACKDROP_ALPHA;
        div()
            .id("now-playing-drawer")
            .debug_selector(|| "now-playing-drawer".to_string())
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .bottom(px(PLAYER_BAR_HEIGHT))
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
            .child(self.render_cover_column(track, theme))
            .child(
                div()
                    .relative()
                    .w(relative(0.55))
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .border_l_1()
                    .border_color(theme.border_subtle)
                    .child(self.render_tab_bar(theme, cx))
                    .child(div().flex_1().relative().overflow_hidden()),
            )
    }
}
