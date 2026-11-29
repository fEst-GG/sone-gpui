#[cfg(test)]
mod adaptive_tests;
mod drawer_buttons;
mod mini_button;
mod overflow;
pub(crate) mod quality_badge;
#[cfg(test)]
mod tests;
mod track_info;
mod transport;
mod volume_slider;

use std::time::Duration;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::animation::{Curve, Transition};
use crate::appearance::DerivedTheme;
use crate::collection::{HeartButton, HeartTarget, Library};
use crate::icon_button::IconButton;
use crate::maximized_player::MaximizedPlayer;
use crate::menu::{new_more_button, MenuTarget, TrackTarget};
use crate::mini_player::MiniPlayer;
use crate::navigation::ViewSelected;
use crate::now_playing::{Drawer, DrawerTab, PLAYER_BAR_HEIGHT};
use crate::pages::measure::MeasuredBounds;
use crate::pages::CurrentUser;
use crate::playback::Player;
use crate::window_layout::AdaptiveLayout;
use drawer_buttons::render_drawer_button;
use mini_button::{render_mini_player_button, toggle_mini_player};
use overflow::BarLayout;
use quality_badge::{render_quality_badge, resolve_quality_badge};
pub(crate) use transport::{TransportControls, TransportStyle};
pub(crate) use volume_slider::VolumeSlider;

const COVER_ZOOM_DURATION: Duration = Duration::from_millis(500);

pub struct PlayerBar {
    player: Entity<Player>,
    volume_slider: Entity<VolumeSlider>,
    compact_volume_slider: Entity<VolumeSlider>,
    layout: Entity<AdaptiveLayout>,
    is_overflow_open: bool,
    overflow_bounds: MeasuredBounds,
    transport: Entity<TransportControls>,
    cover_zoom: Transition,
    _player_observation: Subscription,
    _library_observation: Subscription,
    _drawer_observation: Subscription,
    _mini_player_observation: Subscription,
    _user_observation: Subscription,
    _layout_observation: Subscription,
}

impl EventEmitter<ViewSelected> for PlayerBar {}

impl PlayerBar {
    pub fn new(player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        let player_observation = cx.observe(&player, |_, _, cx| cx.notify());
        let library_observation = cx.observe(&Library::global(cx), |_, _, cx| cx.notify());
        let drawer_observation = cx.observe(&Drawer::global(cx), |_, _, cx| cx.notify());
        let mini_player_observation = cx.observe(&MiniPlayer::global(cx), |_, _, cx| cx.notify());
        let user_observation = cx.observe_global::<CurrentUser>(|_, cx| cx.notify());
        let layout = AdaptiveLayout::global(cx);
        let layout_observation = cx.observe(&layout, |this, _, cx| {
            this.is_overflow_open = false;
            cx.notify();
        });
        Self {
            compact_volume_slider: cx.new(|cx| VolumeSlider::new_compact(player.clone(), cx)),
            layout,
            is_overflow_open: false,
            overflow_bounds: MeasuredBounds::default(),
            volume_slider: cx.new(|cx| VolumeSlider::new(player.clone(), 120., cx)),
            transport: cx
                .new(|cx| TransportControls::new(player.clone(), TransportStyle::PLAYER_BAR, cx)),
            player,
            cover_zoom: Transition::new(0., COVER_ZOOM_DURATION, Curve::Standard),
            _player_observation: player_observation,
            _library_observation: library_observation,
            _drawer_observation: drawer_observation,
            _mini_player_observation: mini_player_observation,
            _user_observation: user_observation,
            _layout_observation: layout_observation,
        }
    }
}

impl Render for PlayerBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(test)]
        crate::redraw::record_render(cx);
        let theme = *DerivedTheme::global(cx);
        let player = self.player.read(cx);
        let has_track = player.current_track().is_some();
        let is_mini_player_open = MiniPlayer::global(cx).read(cx).is_open();
        let heart_target = player.current_track().map(HeartTarget::for_track);
        let menu_target = player.current_track().map(|track| TrackTarget {
            track: track.clone(),
            playlist: None,
        });
        let badge = resolve_quality_badge(
            player.stream_info(),
            player
                .current_track()
                .and_then(|track| track.audio_quality.as_deref()),
        );
        let layout = BarLayout::for_class(self.layout.read(cx).class());
        let (inline_badge, overflow_badge) = match layout.has_inline_badge {
            true => (badge, None),
            false => (None, badge),
        };
        let side_min_width = if layout.is_compact { 0. } else { 180. };
        div()
            .w_full()
            .h(px(PLAYER_BAR_HEIGHT))
            .flex_shrink_0()
            .bg(theme.bg_elevated)
            .border_t_1()
            .border_color(theme.border_subtle)
            .map(|this| match layout.is_compact {
                true => this.px_2(),
                false => this.px_4(),
            })
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .w(relative(0.3))
                    .min_w(px(side_min_width))
                    .flex()
                    .items_center()
                    .map(|this| match layout.is_compact {
                        true => this.gap_2().min_w_0().overflow_hidden(),
                        false => this.gap_3(),
                    })
                    .child(self.render_track_info(&theme, window, cx))
                    .when(layout.has_track_actions, |this| {
                        this.when_some(heart_target, |this, target| {
                            this.child(
                                div()
                                    .ml_1()
                                    .flex_shrink_0()
                                    .child(HeartButton::for_player_bar("player-heart", target)),
                            )
                        })
                        .when_some(menu_target, |this, target| {
                            this.child(render_menu_button(target))
                        })
                    }),
            )
            .child(self.transport.clone())
            .child(
                div()
                    .w(relative(0.3))
                    .min_w(px(side_min_width))
                    .flex()
                    .items_center()
                    .justify_end()
                    .map(|this| match layout.is_compact {
                        true => this.gap_2().min_w_0(),
                        false => this.gap_4(),
                    })
                    .when_some(inline_badge, |this, badge| {
                        this.child(render_quality_badge(&badge, &theme))
                    })
                    .map(|this| match layout.is_compact {
                        true => this.child(self.compact_volume_slider.clone()).child(
                            self.render_overflow_menu(
                                overflow_badge.as_ref(),
                                has_track,
                                is_mini_player_open,
                                &theme,
                                cx,
                            ),
                        ),
                        false => this
                            .child(render_drawer_button(DrawerTab::Lyrics, "Lyrics", cx))
                            .child(self.volume_slider.clone())
                            .child(render_drawer_button(DrawerTab::Queue, "Play queue", cx))
                            .when(has_track, |this| {
                                this.child(
                                    render_mini_player_button(is_mini_player_open)
                                        .on_click(|_, _, cx| toggle_mini_player(cx)),
                                )
                                .child(
                                    IconButton::new("maximize", "icons/maximize-2.svg")
                                        .tooltip("Fullscreen player")
                                        .on_click(|_, _, cx| open_maximized_player(cx)),
                                )
                            }),
                    }),
            )
    }
}

fn open_maximized_player(cx: &mut App) {
    MaximizedPlayer::global(cx).update(cx, |state, cx| state.set_open(true, cx));
}

fn render_menu_button(target: TrackTarget) -> impl IntoElement {
    div().ml(px(2.)).flex_shrink_0().child(new_more_button(
        "player-more",
        MenuTarget::Track(Box::new(target)),
    ))
}
