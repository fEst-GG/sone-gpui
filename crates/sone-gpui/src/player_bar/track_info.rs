use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::PlayerBar;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::library::{format_artist_names, format_display_title};
use crate::now_playing::Drawer;

impl PlayerBar {
    pub(super) fn render_track_info(&self, theme: &DerivedTheme, cx: &App) -> AnyElement {
        let player = self.player.read(cx);
        let Some(track) = player.current_track() else {
            return div()
                .text_size(px(14.))
                .font_weight(TypeRole::BodyMedium.weight())
                .text_color(theme.text_faint)
                .child("No track playing")
                .into_any_element();
        };
        let drawer = Drawer::global(cx);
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
                    .rounded_md()
                    .overflow_hidden()
                    .bg(theme.bg_surface_hover)
                    .shadow_lg()
                    .child(TidalImage::new(
                        track
                            .album
                            .as_ref()
                            .and_then(|album| album.cover.as_deref())
                            .and_then(|id| to_tidal_image_url(id, 160)),
                        ImageKind::Album,
                    )),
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
