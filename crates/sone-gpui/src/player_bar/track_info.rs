use std::time::Instant;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{PlayerBar, COVER_ZOOM_DURATION};
use crate::appearance::{ease_standard, DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::library::{format_artist_names, format_display_title};
use crate::now_playing::{Drawer, Transition};

const COVER_ZOOM_INSET: f32 = 0.05;

impl PlayerBar {
    pub(super) fn render_track_info(
        &mut self,
        theme: &DerivedTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let player = self.player.read(cx);
        let Some(track) = player.current_track() else {
            self.cover_zoom = Transition::new(0., COVER_ZOOM_DURATION, ease_standard);
            return div().into_any_element();
        };
        let drawer = Drawer::global(cx);
        let now = Instant::now();
        if self.cover_zoom.is_running(now) {
            window.request_animation_frame();
        }
        let zoom_inset = COVER_ZOOM_INSET * self.cover_zoom.value(now);
        let source_name = player
            .source()
            .map(|source| SharedString::from(source.name.clone()));
        div()
            .flex()
            .items_center()
            .gap_3()
            .min_w_0()
            .child(
                div()
                    .id("track-art")
                    .debug_selector(|| "track-art".to_string())
                    .size(px(64.))
                    .flex_shrink_0()
                    .cursor_pointer()
                    .on_click(move |_, _, cx| drawer.update(cx, |drawer, cx| drawer.toggle(cx)))
                    .on_hover(cx.listener(|this, is_hovered: &bool, _, cx| {
                        this.cover_zoom
                            .retarget(f32::from(u8::from(*is_hovered)), Instant::now());
                        cx.notify();
                    }))
                    .rounded_md()
                    .overflow_hidden()
                    .relative()
                    .bg(theme.bg_surface_hover)
                    .shadow_lg()
                    .child(
                        div()
                            .debug_selector(|| "track-art-image".to_string())
                            .absolute()
                            .top(relative(-zoom_inset))
                            .bottom(relative(-zoom_inset))
                            .left(relative(-zoom_inset))
                            .right(relative(-zoom_inset))
                            .child(
                                TidalImage::new(
                                    track
                                        .album
                                        .as_ref()
                                        .and_then(|album| album.cover.as_deref())
                                        .and_then(|id| to_tidal_image_url(id, 160)),
                                    ImageKind::Album,
                                )
                                .rounded(px(6.)),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(16.25))
                            .font_weight(TypeRole::TitleSmall.emphasized_weight())
                            .text_color(theme.text_primary)
                            .truncate()
                            .child(format_display_title(track)),
                    )
                    .child(
                        div()
                            .mt(px(2.))
                            .text_size(px(11.))
                            .font_weight(TypeRole::BodySmall.weight())
                            .text_color(theme.text_secondary)
                            .truncate()
                            .child(format_artist_names(track)),
                    )
                    .when_some(source_name, |this, name| {
                        this.child(
                            div()
                                .mt(px(6.))
                                .flex()
                                .min_w_0()
                                .text_size(px(10.))
                                .font_weight(TypeRole::LabelSmall.weight())
                                .text_color(theme.text_faint)
                                .child(div().flex_shrink_0().child("Playing from\u{a0}"))
                                .child(div().underline().truncate().child(name)),
                        )
                    }),
            )
            .into_any_element()
    }
}
