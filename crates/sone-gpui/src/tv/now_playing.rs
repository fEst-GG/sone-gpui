use gpui_kit::*;

use super::button::{render_button, ButtonStyle};
use super::focus::FocusRing;
use super::TvRequest;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::format::format_time;
use crate::library::{format_artist_names, track_cover_id};
use crate::playback::{Player, PositionChanged, Repeat};

const COVER_SIZE_PX: f32 = 420.;

pub struct TvNowPlaying {
    player: Entity<Player>,
    ring: FocusRing,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<TvRequest> for TvNowPlaying {}

impl TvNowPlaying {
    pub fn new(player: Entity<Player>, ring: FocusRing, cx: &mut Context<Self>) -> Self {
        let subscriptions = [
            cx.observe(&player, |_, _, cx| cx.notify()),
            cx.subscribe(&player, |_, _, _: &PositionChanged, cx| cx.notify()),
        ];
        Self {
            player,
            ring,
            _subscriptions: subscriptions,
        }
    }

    fn render_transport_button(
        &self,
        id: &'static str,
        icon: &'static str,
        style: ButtonStyle,
        action: fn(&mut Player, &mut Context<Player>),
        theme: &DerivedTheme,
    ) -> impl IntoElement {
        let player = self.player.clone();
        render_button(&self.ring, id, Some(icon), None, style, theme)
            .group("tv-transport")
            .with_default(id == "tv-play")
            .on_press(move |_, cx| player.update(cx, action))
    }

    fn render_idle(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let entity = cx.entity().downgrade();
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_6()
            .child(div().text_size(px(28.)).child("Nothing is playing"))
            .child(
                render_button(
                    &self.ring,
                    "tv-go-home",
                    None,
                    Some("Go to Home".into()),
                    ButtonStyle::Primary,
                    theme,
                )
                .with_default(true)
                .on_press(move |_, cx| {
                    entity.update(cx, |_, cx| cx.emit(TvRequest::ShowHome)).ok();
                }),
            )
    }
}

impl Render for TvNowPlaying {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let player = self.player.read(cx);
        let Some(track) = player.current_track().cloned() else {
            return self.render_idle(&theme, cx);
        };
        let is_playing = player.is_playing();
        let is_shuffled = player.is_shuffled();
        let repeat = player.repeat();
        let duration = track.duration as f32;
        let position = player.position_secs().min(duration.max(0.));
        let progress = if duration > 0. {
            (position / duration).clamp(0., 1.)
        } else {
            0.
        };
        let cover_url = track_cover_id(&track).and_then(|id| to_tidal_image_url(id, 640));
        let album = track
            .album
            .as_ref()
            .map(|album| album.title.clone())
            .unwrap_or_default();
        let select_style = |is_on: bool| {
            if is_on {
                ButtonStyle::Active
            } else {
                ButtonStyle::Plain
            }
        };
        let (play_icon, repeat_icon) = (
            if is_playing {
                "icons/pause.svg"
            } else {
                "icons/play.svg"
            },
            if repeat == Repeat::One {
                "icons/repeat-1.svg"
            } else {
                "icons/repeat.svg"
            },
        );
        let buttons = div()
            .flex()
            .items_center()
            .gap_4()
            .child(self.render_transport_button(
                "tv-shuffle",
                "icons/shuffle.svg",
                select_style(is_shuffled),
                Player::toggle_shuffle,
                &theme,
            ))
            .child(self.render_transport_button(
                "tv-previous",
                "icons/skip-back.svg",
                ButtonStyle::Plain,
                Player::play_previous,
                &theme,
            ))
            .child(self.render_transport_button(
                "tv-play",
                play_icon,
                ButtonStyle::Primary,
                Player::toggle_play,
                &theme,
            ))
            .child(self.render_transport_button(
                "tv-next",
                "icons/skip-forward.svg",
                ButtonStyle::Plain,
                Player::play_next,
                &theme,
            ))
            .child(self.render_transport_button(
                "tv-repeat",
                repeat_icon,
                select_style(repeat != Repeat::Off),
                Player::cycle_repeat,
                &theme,
            ));
        div()
            .size_full()
            .flex()
            .items_center()
            .gap(px(64.))
            .px(px(96.))
            .child(
                div()
                    .size(px(COVER_SIZE_PX))
                    .flex_shrink_0()
                    .rounded(px(12.))
                    .overflow_hidden()
                    .bg(theme.bg_surface_hover)
                    .child(TidalImage::new(cover_url, ImageKind::Album).rounded(px(12.))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .debug_selector(|| "tv-now-playing-title".into())
                            .text_size(px(44.))
                            .font_weight(TypeRole::DisplaySmall.emphasized_weight())
                            .truncate()
                            .child(track.title.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(24.))
                            .truncate()
                            .child(format_artist_names(&track)),
                    )
                    .child(
                        div()
                            .text_size(px(20.))
                            .text_color(theme.text_muted)
                            .truncate()
                            .child(album),
                    )
                    .child(
                        div()
                            .mt_6()
                            .h(px(6.))
                            .w_full()
                            .rounded_full()
                            .bg(theme.slider_track)
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(progress))
                                    .rounded_full()
                                    .bg(theme.accent),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .text_size(px(16.))
                            .text_color(theme.text_muted)
                            .child(format_time(position))
                            .child(format_time(duration)),
                    )
                    .child(div().mt_6().child(buttons)),
            )
    }
}
