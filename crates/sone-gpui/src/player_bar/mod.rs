mod drawer_buttons;
mod mini_button;
pub(crate) mod quality_badge;
#[cfg(test)]
mod tests;
mod track_info;
mod transport;
mod volume_slider;

use std::time::Duration;

use crate::appearance::new_tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::{ease_standard, DerivedTheme};
use crate::collection::{HeartButton, HeartTarget, Library};
use crate::maximized_player::MaximizedPlayer;
use crate::menu::{AnchorButton, MenuAnchor, MenuHost, MenuTarget, TrackTarget};
use crate::mini_player::MiniPlayer;
use crate::navigation::ViewSelected;
use crate::now_playing::{Drawer, DrawerTab, Transition, PLAYER_BAR_HEIGHT};
use crate::pages::CurrentUser;
use crate::playback::Player;
use drawer_buttons::render_drawer_button;
use mini_button::render_mini_player_button;
use quality_badge::{render_quality_badge, resolve_quality_badge};
pub(crate) use transport::{TransportControls, TransportStyle};
pub(crate) use volume_slider::VolumeSlider;

const COVER_ZOOM_DURATION: Duration = Duration::from_millis(500);

pub struct PlayerBar {
    player: Entity<Player>,
    volume_slider: Entity<VolumeSlider>,
    transport: Entity<TransportControls>,
    cover_zoom: Transition,
    _player_observation: Subscription,
    _library_observation: Subscription,
    _drawer_observation: Subscription,
    _mini_player_observation: Subscription,
    _user_observation: Subscription,
}

impl EventEmitter<ViewSelected> for PlayerBar {}

impl PlayerBar {
    pub fn new(player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        let player_observation = cx.observe(&player, |_, _, cx| cx.notify());
        let library_observation = cx.observe(&Library::global(cx), |_, _, cx| cx.notify());
        let drawer_observation = cx.observe(&Drawer::global(cx), |_, _, cx| cx.notify());
        let mini_player_observation = cx.observe(&MiniPlayer::global(cx), |_, _, cx| cx.notify());
        let user_observation = cx.observe_global::<CurrentUser>(|_, cx| cx.notify());
        Self {
            volume_slider: cx.new(|cx| VolumeSlider::new(player.clone(), 120., cx)),
            transport: cx
                .new(|cx| TransportControls::new(player.clone(), TransportStyle::PLAYER_BAR, cx)),
            player,
            cover_zoom: Transition::new(0., COVER_ZOOM_DURATION, ease_standard),
            _player_observation: player_observation,
            _library_observation: library_observation,
            _drawer_observation: drawer_observation,
            _mini_player_observation: mini_player_observation,
            _user_observation: user_observation,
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
        div()
            .w_full()
            .h(px(PLAYER_BAR_HEIGHT))
            .flex_shrink_0()
            .bg(theme.bg_elevated)
            .border_t_1()
            .border_color(theme.border_subtle)
            .px_4()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .w(relative(0.3))
                    .min_w(px(180.))
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(self.render_track_info(&theme, window, cx))
                    .when_some(heart_target, |this, target| {
                        this.child(
                            div()
                                .ml_1()
                                .child(HeartButton::for_player_bar("player-heart", target)),
                        )
                    })
                    .when_some(menu_target, |this, target| {
                        this.child(render_menu_button(target, &theme))
                    }),
            )
            .child(self.transport.clone())
            .child(
                div()
                    .w(relative(0.3))
                    .min_w(px(180.))
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_4()
                    .when_some(badge, |this, badge| {
                        this.child(render_quality_badge(&badge, &theme))
                    })
                    .child(render_drawer_button(
                        DrawerTab::Lyrics,
                        "Lyrics",
                        &theme,
                        cx,
                    ))
                    .child(self.volume_slider.clone())
                    .child(render_drawer_button(
                        DrawerTab::Queue,
                        "Play queue",
                        &theme,
                        cx,
                    ))
                    .when(has_track, |this| {
                        this.child(
                            render_mini_player_button(is_mini_player_open, &theme).on_click(
                                |_, _, cx| {
                                    MiniPlayer::global(cx)
                                        .update(cx, |mini_player, cx| mini_player.toggle(cx));
                                },
                            ),
                        )
                    })
                    .when(has_track, |this| {
                        this.child(
                            render_icon_button(
                                "maximize",
                                "icons/maximize-2.svg",
                                "Fullscreen player",
                                &theme,
                            )
                            .on_click(|_, _, cx| {
                                MaximizedPlayer::global(cx)
                                    .update(cx, |state, cx| state.set_open(true, cx));
                            }),
                        )
                    }),
            )
    }
}

fn render_menu_button(target: TrackTarget, theme: &DerivedTheme) -> impl IntoElement {
    let button = AnchorButton {
        id: "player-more".into(),
        icon: "icons/ellipsis.svg",
        icon_size: 16.,
        padding: 0.,
        tooltip: Some("More options"),
        color: theme.text_faint,
    };
    div()
        .ml(px(2.))
        .flex_shrink_0()
        .child(button.render(theme, move |bounds, window, cx| {
            let target = MenuTarget::Track(Box::new(target.clone()));
            MenuHost::open(target, MenuAnchor::Button(bounds), window, cx);
        }))
}

fn render_icon_button(
    id: &'static str,
    icon: &'static str,
    tooltip: &'static str,
    theme: &DerivedTheme,
) -> Stateful<Div> {
    let hover_text = theme.text_primary;
    div()
        .id(id)
        .debug_selector(|| id.to_string())
        .group(id)
        .cursor_pointer()
        .tooltip(move |window, cx| new_tooltip(tooltip).build(window, cx))
        .child(
            svg()
                .path(icon)
                .size(px(16.))
                .text_color(theme.text_faint)
                .group_hover(id, move |style| style.text_color(hover_text)),
        )
}
