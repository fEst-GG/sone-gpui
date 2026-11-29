mod controls;
mod queue;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use self::controls::{add_arrow_steps, render_bar, render_toggle, render_transport};
use self::queue::render_queue;
use super::button::{render_button, ButtonStyle};
use super::focus::FocusRing;
use super::keys::{MediaCommand, SEEK_STEP_SECS, VOLUME_STEP};
use super::TvRequest;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::collection::{HeartTarget, Library};
use crate::format::format_time;
use crate::library::{format_artist_names, track_cover_id};
use crate::now_playing::lyrics::LyricsView;
use crate::now_playing::DrawerTab;
use crate::playback::{Player, PositionChanged};

const COVER_SIZE_PX: f32 = 420.;

pub struct TvNowPlaying {
    player: Entity<Player>,
    ring: FocusRing,
    scroll: ScrollHandle,
    lyrics: Option<Entity<LyricsView>>,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<TvRequest> for TvNowPlaying {}

impl TvNowPlaying {
    pub fn new(player: Entity<Player>, ring: FocusRing, cx: &mut Context<Self>) -> Self {
        let subscriptions = [
            cx.observe(&player, |_, _, cx| cx.notify()),
            cx.subscribe(&player, |_, _, _: &PositionChanged, cx| cx.notify()),
            cx.observe(&Library::global(cx), |_, _, cx| cx.notify()),
        ];
        Self {
            player,
            ring,
            scroll: ScrollHandle::new(),
            lyrics: None,
            _subscriptions: subscriptions,
        }
    }

    fn toggle_lyrics(&mut self, cx: &mut Context<Self>) {
        self.lyrics = match self.lyrics.take() {
            Some(_) => None,
            None => Some(cx.new(|cx| LyricsView::new(self.player.clone(), cx))),
        };
        cx.notify();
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

    fn render_artwork(&self, track: &TidalTrack, theme: &DerivedTheme) -> Div {
        let frame = div()
            .size(px(COVER_SIZE_PX))
            .flex_shrink_0()
            .rounded(px(12.))
            .overflow_hidden()
            .bg(theme.bg_surface_hover);
        match &self.lyrics {
            Some(lyrics) => frame
                .debug_selector(|| "tv-lyrics".into())
                .child(lyrics.clone()),
            None => {
                let cover_url = track_cover_id(track).and_then(|id| to_tidal_image_url(id, 640));
                frame.child(TidalImage::new(cover_url, ImageKind::Album).rounded(px(12.)))
            }
        }
    }

    fn render_actions(
        &self,
        track: &TidalTrack,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let heart = HeartTarget::for_track(track);
        let like_icon = match heart.is_favorite(cx) {
            true => "icons/heart-filled.svg",
            false => "icons/heart.svg",
        };
        let like_button = render_toggle(
            &self.ring,
            "tv-like",
            like_icon,
            heart.is_favorite(cx),
            theme,
        )
        .scroller(&self.scroll)
        .on_press(move |_, cx| heart.toggle(cx));
        let entity = cx.entity().downgrade();
        let lyrics_button = render_toggle(
            &self.ring,
            "tv-lyrics-toggle",
            "icons/mic-vocal.svg",
            self.lyrics.is_some(),
            theme,
        )
        .scroller(&self.scroll)
        .on_press(move |_, cx| {
            entity
                .update(cx, |screen, cx| screen.toggle_lyrics(cx))
                .ok();
        });
        div()
            .flex()
            .items_center()
            .gap_4()
            .child(like_button)
            .child(lyrics_button)
    }

    fn render_volume(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Option<Div> {
        let player = self.player.read(cx);
        if player.is_bit_perfect() {
            return None;
        }
        let volume_bar = add_arrow_steps(
            render_bar(&self.ring, "tv-volume", player.volume(), theme),
            &self.player,
            MediaCommand::VolumeBy,
            VOLUME_STEP,
        )
        .scroller(&self.scroll);
        let icon = svg()
            .path("icons/volume-2.svg")
            .size(px(24.))
            .text_color(theme.text_muted);
        Some(
            div()
                .flex()
                .items_center()
                .gap_4()
                .child(icon)
                .child(div().w(px(320.)).child(volume_bar)),
        )
    }

    fn render_track(
        &self,
        track: &TidalTrack,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let player = self.player.read(cx);
        let duration = track.duration as f32;
        let position = player.position_secs().min(duration.max(0.));
        let progress = if duration > 0. {
            position / duration
        } else {
            0.
        };
        let album = track
            .album
            .as_ref()
            .map(|album| album.title.clone())
            .unwrap_or_default();
        let seek_bar = add_arrow_steps(
            render_bar(&self.ring, "tv-seek", progress, theme),
            &self.player,
            MediaCommand::SeekBy,
            SEEK_STEP_SECS,
        )
        .scroller(&self.scroll);
        div()
            .flex()
            .items_center()
            .gap(px(64.))
            .px(px(96.))
            .py(px(48.))
            .child(self.render_artwork(track, theme))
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
                            .child(format_artist_names(track)),
                    )
                    .child(
                        div()
                            .text_size(px(20.))
                            .text_color(theme.text_muted)
                            .truncate()
                            .child(album),
                    )
                    .child(div().mt_6().child(seek_bar))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .text_size(px(16.))
                            .text_color(theme.text_muted)
                            .child(format_time(position))
                            .child(format_time(duration)),
                    )
                    .child(div().mt_6().child(render_transport(
                        &self.ring,
                        &self.player,
                        &self.scroll,
                        theme,
                        cx,
                    )))
                    .child(div().mt_4().child(self.render_actions(track, theme, cx)))
                    .children(
                        self.render_volume(theme, cx)
                            .map(|volume| div().mt_4().child(volume)),
                    ),
            )
    }
}

impl Render for TvNowPlaying {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let Some(track) = self.player.read(cx).current_track().cloned() else {
            return self.render_idle(&theme, cx).into_any_element();
        };
        let queue = render_queue(
            &self.ring,
            &self.player,
            DrawerTab::Queue.label(),
            &self.scroll,
            &theme,
            cx,
        );
        div()
            .id("tv-now-playing")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .pb(px(48.))
            .flex()
            .flex_col()
            .gap(px(32.))
            .child(self.render_track(&track, &theme, cx))
            .when_some(queue, |this, queue| this.child(queue))
            .into_any_element()
    }
}
