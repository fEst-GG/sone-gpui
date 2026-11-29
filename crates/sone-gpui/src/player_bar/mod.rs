#[cfg(test)]
mod adaptive_tests;
mod drawer_buttons;
mod mini_button;
mod overflow;
pub(crate) mod quality_badge;
mod secondary_slot;
#[cfg(test)]
mod tests;
mod track_info;
mod transport;
mod volume_slider;

use std::time::Duration;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::animation::{Curve, Motion, Transition};
use crate::appearance::DerivedTheme;
use crate::collection::{HeartButton, HeartTarget, Library};
use crate::maximized_player::MaximizedPlayer;
use crate::menu::{new_more_button, MenuTarget, TrackTarget};
use crate::mini_player::MiniPlayer;
use crate::navigation::ViewSelected;
use crate::now_playing::{Drawer, PLAYER_BAR_HEIGHT};
use crate::pages::measure::MeasuredBounds;
use crate::pages::CurrentUser;
use crate::playback::Player;
use crate::window_layout::{AdaptiveLayout, ClassScene, Shell};
use overflow::BarLayout;
use quality_badge::{render_quality_badge, resolve_quality_badge};
use secondary_slot::SecondarySlot;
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
    secondary: SecondarySlot,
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
        let layout_observation = cx.observe(&layout, |this, layout, cx| {
            this.is_overflow_open = false;
            let (class, change) =
                layout.read_with(cx, |layout, _| (layout.class(), layout.class_change()));
            let is_compact = BarLayout::for_class(class).is_compact;
            let now = cx.background_executor().now();
            this.secondary
                .follow(is_compact, change, Motion::read(cx), now);
            cx.notify();
        });
        let is_compact = BarLayout::for_class(layout.read(cx).class()).is_compact;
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
            secondary: SecondarySlot::new(is_compact),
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
        let class = match ClassScene::read(cx) {
            Some(scene) if scene.shell() != Shell::Desktop => scene.previous_class(),
            _ => self.layout.read(cx).class(),
        };
        let layout = BarLayout::for_class(class);
        let now = cx.background_executor().now();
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
            .px(px(self.secondary.compute_bar_padding(now)))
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
                    .when(layout.is_compact, |this| this.min_w_0())
                    .when_some(inline_badge, |this, badge| {
                        this.child(render_quality_badge(&badge, &theme))
                    })
                    .child(self.render_secondary_slot(
                        overflow_badge.as_ref(),
                        has_track,
                        is_mini_player_open,
                        &theme,
                        window,
                        cx,
                    )),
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
