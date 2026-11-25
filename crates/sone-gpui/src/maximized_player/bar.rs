use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use super::view::MaximizedView;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::library::{
    format_artist_names, format_display_title, render_ai_badge, render_explicit_badge,
    track_cover_id,
};
use crate::player_bar::quality_badge::{render_quality_badge, resolve_quality_badge};

const GRADIENT_ALPHA_DARK: f32 = 0.6;
const GRADIENT_ALPHA_LIGHT: f32 = 0.7;

impl MaximizedView {
    pub(super) fn render_bar(
        &self,
        track: &TidalTrack,
        opacity: f32,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_visible = self.controls.is_visible();
        let tint = if theme.is_dark {
            rgba(0x000000ff).alpha(GRADIENT_ALPHA_DARK)
        } else {
            theme.bg_base.alpha(GRADIENT_ALPHA_LIGHT)
        };
        let player = self.player.read(cx);
        let badge = resolve_quality_badge(player.stream_info(), track.audio_quality.as_deref());
        div()
            .debug_selector(|| "maximized-bar".to_string())
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .px_6()
            .pb_4()
            .pt_8()
            .opacity(opacity)
            .bg(linear_gradient(
                0.,
                linear_color_stop(tint, 0.),
                linear_color_stop(tint.alpha(0.), 1.),
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(render_track_summary(track, theme))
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
                                this.child(render_quality_badge(&badge, theme))
                            })
                            .child(self.render_lyrics_button(theme, cx))
                            .child(self.volume.clone())
                            .child(self.render_exit_button(theme, cx)),
                    ),
            )
            .when(!is_visible, |this| {
                this.child(
                    div()
                        .debug_selector(|| "maximized-controls-hidden".to_string())
                        .absolute()
                        .inset_0()
                        .occlude()
                        .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                            this.wake(Some(event.position), window, cx);
                        })),
                )
            })
    }

    fn render_lyrics_button(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Stateful<Div> {
        let is_active = self.state.read(cx).is_lyrics_shown();
        let hover_text = theme.text_primary;
        let color = if is_active {
            theme.accent
        } else {
            theme.text_faint
        };
        let selector = if is_active {
            "maximized-lyrics-button-active"
        } else {
            "maximized-lyrics-button-idle"
        };
        div()
            .id("maximized-lyrics-button")
            .debug_selector(|| selector.to_string())
            .group("maximized-lyrics-button")
            .relative()
            .cursor_pointer()
            .tooltip(|window, cx| Tooltip::new("Lyrics").build(window, cx))
            .on_click(cx.listener(|this, _, _, cx| {
                this.state.update(cx, |state, cx| state.toggle_lyrics(cx));
            }))
            .child(
                svg()
                    .path("icons/mic-vocal.svg")
                    .size(px(18.))
                    .text_color(color)
                    .when(!is_active, |this| {
                        this.group_hover("maximized-lyrics-button", move |style| {
                            style.text_color(hover_text)
                        })
                    }),
            )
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

    fn render_exit_button(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Stateful<Div> {
        let hover_text = theme.text_primary;
        div()
            .id("maximized-exit")
            .debug_selector(|| "maximized-exit".to_string())
            .group("maximized-exit")
            .cursor_pointer()
            .tooltip(|window, cx| Tooltip::new("Exit fullscreen").build(window, cx))
            .on_click(cx.listener(|this, _, _, cx| {
                this.state.update(cx, |state, cx| state.set_open(false, cx));
            }))
            .child(
                svg()
                    .path("icons/minimize-2.svg")
                    .size(px(18.))
                    .text_color(theme.text_faint)
                    .group_hover("maximized-exit", move |style| style.text_color(hover_text)),
            )
    }
}

fn render_track_summary(track: &TidalTrack, theme: &DerivedTheme) -> impl IntoElement {
    let cover_url = track_cover_id(track).and_then(|id| to_tidal_image_url(id, 160));
    div()
        .w(relative(0.3))
        .min_w(px(180.))
        .flex()
        .items_center()
        .gap_3()
        .child(
            div()
                .size(px(48.))
                .flex_shrink_0()
                .rounded_md()
                .overflow_hidden()
                .bg(theme.bg_surface_hover)
                .shadow_lg()
                .child(TidalImage::new(cover_url, ImageKind::Album).rounded(px(6.))),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .justify_center()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .min_w_0()
                        .child(
                            div()
                                .min_w_0()
                                .text_size(px(13.))
                                .line_height(px(16.25))
                                .font_weight(TypeRole::TitleSmall.emphasized_weight())
                                .text_color(theme.text_primary)
                                .truncate()
                                .child(format_display_title(track)),
                        )
                        .when(track.explicit == Some(true), |this| {
                            this.child(render_explicit_badge(theme))
                        })
                        .when(track.ai == Some(true), |this| {
                            this.child(render_ai_badge(theme))
                        }),
                )
                .child(
                    div()
                        .mt(px(2.))
                        .text_size(px(11.))
                        .font_weight(TypeRole::BodySmall.weight())
                        .text_color(theme.text_secondary)
                        .truncate()
                        .child(format_artist_names(track)),
                ),
        )
}
