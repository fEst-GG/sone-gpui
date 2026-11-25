mod drawer_buttons;
mod mini_button;
pub(crate) mod quality_badge;
#[cfg(test)]
mod tests;
mod track_info;
mod transport;
mod volume_slider;

use gpui_kit::base::slider::{SliderEvent, SliderState};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::DerivedTheme;
use crate::collection::{HeartButton, HeartTarget, Library};
use crate::menu::{AnchorButton, MenuAnchor, MenuHost, MenuTarget, TrackTarget};
use crate::now_playing::{Drawer, DrawerTab};
use crate::playback::Player;
use drawer_buttons::render_drawer_button;
use mini_button::render_mini_player_button;
use quality_badge::{render_quality_badge, resolve_quality_badge};
use volume_slider::VolumeSlider;

pub struct PlayerBar {
    player: Entity<Player>,
    volume_slider: Entity<VolumeSlider>,
    seek_slider: Entity<SliderState>,
    drag_ratio: Option<f32>,
    is_time_left_shown: bool,
    _seek_subscription: Subscription,
    _player_observation: Subscription,
    _library_observation: Subscription,
    _drawer_observation: Subscription,
}

impl PlayerBar {
    pub fn new(player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        let seek_slider = cx.new(|_| SliderState::new().min(0.).max(1.).step(0.001));
        let seek_subscription =
            cx.subscribe(
                &seek_slider,
                |this, _, event: &SliderEvent, cx| match event {
                    SliderEvent::Change(value) => {
                        this.drag_ratio = Some(value.end());
                        cx.notify();
                    }
                    SliderEvent::Release(value) => {
                        this.drag_ratio = None;
                        let ratio = value.end();
                        this.player.update(cx, |player, cx| {
                            let duration = player.current_track().map_or(0, |track| track.duration);
                            player.seek(ratio * duration as f32, cx);
                        });
                        cx.notify();
                    }
                },
            );
        let player_observation = cx.observe(&player, |_, _, cx| cx.notify());
        let library_observation = cx.observe(&Library::global(cx), |_, _, cx| cx.notify());
        let drawer_observation = cx.observe(&Drawer::global(cx), |_, _, cx| cx.notify());
        Self {
            volume_slider: cx.new(|cx| VolumeSlider::new(player.clone(), cx)),
            player,
            seek_slider,
            drag_ratio: None,
            is_time_left_shown: false,
            _seek_subscription: seek_subscription,
            _player_observation: player_observation,
            _library_observation: library_observation,
            _drawer_observation: drawer_observation,
        }
    }
}

impl Render for PlayerBar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let player = self.player.read(cx);
        let has_track = player.current_track().is_some();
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
            .h(px(90.))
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
                    .child(self.render_track_info(&theme, cx))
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
            .child(self.render_transport(&theme, cx))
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
                        this.child(render_mini_player_button(false, &theme))
                    })
                    .when(has_track, |this| {
                        this.child(render_icon_button(
                            "maximize",
                            "icons/maximize-2.svg",
                            &theme,
                        ))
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
        tooltip: "More options",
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

fn render_round_button(
    id: &'static str,
    icon: &'static str,
    icon_size: f32,
    theme: &DerivedTheme,
) -> Stateful<Div> {
    let hover_bg = theme.border_subtle;
    div()
        .id(id)
        .size(px(32.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .child(
            svg()
                .path(icon)
                .size(px(icon_size))
                .text_color(theme.text_secondary),
        )
}

fn render_mode_button(
    id: &'static str,
    icon: &'static str,
    is_active: bool,
    badge: Option<&'static str>,
    theme: &DerivedTheme,
) -> Stateful<Div> {
    let hover_bg = theme.border_subtle;
    let hover_color = theme.text_primary;
    let color = if is_active {
        theme.accent
    } else {
        theme.text_secondary
    };
    div()
        .id(id)
        .group(id)
        .relative()
        .size(px(32.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(!is_active, |this| {
            this.hover(move |style| style.bg(hover_bg))
        })
        .child(
            svg()
                .path(icon)
                .size(px(15.))
                .text_color(color)
                .when(!is_active, |this| {
                    this.group_hover(id, move |style| style.text_color(hover_color))
                }),
        )
        .when_some(badge, |this, badge| {
            this.child(
                div()
                    .absolute()
                    .top(px(-2.))
                    .right(px(-2.))
                    .size(px(12.))
                    .rounded_full()
                    .bg(theme.accent)
                    .text_color(theme.on_accent)
                    .text_size(px(7.))
                    .font_weight(FontWeight::BOLD)
                    .line_height(relative(1.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(badge),
            )
        })
        .when(is_active, |this| {
            this.child(
                div()
                    .absolute()
                    .bottom(px(-2.))
                    .left(relative(0.5))
                    .ml(px(-2.))
                    .size(px(4.))
                    .rounded_full()
                    .bg(theme.accent),
            )
        })
}

fn render_icon_button(id: &'static str, icon: &'static str, theme: &DerivedTheme) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(|| id.to_string())
        .cursor_pointer()
        .child(svg().path(icon).size(px(16.)).text_color(theme.text_faint))
}
