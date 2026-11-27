use gpui_kit::*;

use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::collection::{HeartButton, HeartTarget, Library};
use crate::icon_button::{IconButton, IconTone};
use crate::library::{format_artist_names, format_display_title, track_cover_id};
use crate::menu::{open_on_right_click, MenuTarget, TrackTarget};
use crate::now_playing::{Drawer, DrawerTab};
use crate::playback::{Player, PositionChanged};

pub const MINI_BAR_HEIGHT: f32 = 56.;
const PROGRESS_HEIGHT: f32 = 2.;
const COVER_SIZE: f32 = 40.;

pub struct MiniBar {
    player: Entity<Player>,
    _observations: [Subscription; 3],
}

impl MiniBar {
    pub fn new(player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        Self {
            _observations: [
                cx.observe(&player, |_, _, cx| cx.notify()),
                cx.subscribe(&player, |_, _, _: &PositionChanged, cx| cx.notify()),
                cx.observe(&Library::global(cx), |_, _, cx| cx.notify()),
            ],
            player,
        }
    }
}

impl Render for MiniBar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let player = self.player.read(cx);
        let Some(track) = player.current_track().cloned() else {
            return div().into_any_element();
        };
        let is_playing = player.is_playing();
        let duration = track.duration as f32;
        let progress = match duration > 0. {
            true => (player.position_secs() / duration).clamp(0., 1.),
            false => 0.,
        };
        let (play_icon, play_tooltip) = match is_playing {
            true => ("icons/pause-filled.svg", "Pause"),
            false => ("icons/play-filled.svg", "Play"),
        };
        let cover_url = track_cover_id(&track).and_then(|id| to_tidal_image_url(id, 160));
        let menu_target = MenuTarget::Track(Box::new(TrackTarget {
            track: track.clone(),
            playlist: None,
        }));
        let player = self.player.clone();
        let hover_bg = theme.bg_surface_hover;
        div()
            .id("mini-bar")
            .debug_selector(|| "mini-bar".to_string())
            .relative()
            .size_full()
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .bg(theme.bg_elevated)
            .cursor_pointer()
            .hover(move |style| style.bg(hover_bg))
            .on_click(|_, _, cx| {
                Drawer::global(cx).update(cx, |drawer, cx| {
                    drawer.toggle_tab(DrawerTab::NowPlaying, cx)
                })
            })
            .on_mouse_down(MouseButton::Right, open_on_right_click(menu_target))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(PROGRESS_HEIGHT))
                    .bg(theme.hl_med)
                    .child(
                        div()
                            .debug_selector(|| "mini-bar-progress".to_string())
                            .h_full()
                            .w(relative(progress))
                            .bg(theme.text_primary),
                    ),
            )
            .child(
                div()
                    .size(px(COVER_SIZE))
                    .flex_shrink_0()
                    .rounded(px(4.))
                    .overflow_hidden()
                    .bg(theme.bg_surface_hover)
                    .child(TidalImage::new(cover_url, ImageKind::Album).rounded(px(4.))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .debug_selector(|| "mini-bar-title".to_string())
                            .truncate()
                            .text_size(px(13.))
                            .line_height(px(18.))
                            .font_weight(TypeRole::TitleSmall.emphasized_weight())
                            .text_color(theme.text_primary)
                            .child(format_display_title(&track)),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(11.))
                            .line_height(px(16.))
                            .font_weight(TypeRole::BodySmall.weight())
                            .text_color(theme.text_secondary)
                            .child(format_artist_names(&track)),
                    ),
            )
            .child(HeartButton::for_player_bar(
                "mini-bar-heart",
                HeartTarget::for_track(&track),
            ))
            .child(
                IconButton::new("mini-bar-play", play_icon)
                    .tone(IconTone::Custom(theme.text_primary))
                    .icon_size(20.)
                    .size(36.)
                    .hover_fill()
                    .tooltip(play_tooltip)
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        player.update(cx, |player, cx| player.toggle_play(cx));
                    }),
            )
            .into_any_element()
    }
}
