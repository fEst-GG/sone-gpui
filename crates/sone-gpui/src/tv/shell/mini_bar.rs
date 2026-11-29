use gpui_kit::*;

use super::TvShell;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::library::{format_artist_names, track_cover_id};
use crate::tv::focus::FocusTarget;

const BAR_HEIGHT_PX: f32 = 96.;
const COVER_SIZE_PX: f32 = 64.;

impl TvShell {
    pub(super) fn render_mini_bar(
        &self,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if self.is_now_playing_open {
            return None;
        }
        let player = self.player.read(cx);
        let track = player.current_track()?;
        let play_icon = match player.is_playing() {
            true => "icons/pause.svg",
            false => "icons/play.svg",
        };
        let cover_url = track_cover_id(track).and_then(|id| to_tidal_image_url(id, 160));
        let content = div()
            .h_full()
            .px_4()
            .flex()
            .items_center()
            .gap_4()
            .child(
                div()
                    .size(px(COVER_SIZE_PX))
                    .flex_shrink_0()
                    .rounded(px(6.))
                    .overflow_hidden()
                    .child(TidalImage::new(cover_url, ImageKind::Album).rounded(px(6.))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .debug_selector(|| "tv-mini-bar-title".into())
                            .text_size(px(20.))
                            .font_weight(TypeRole::BodyLarge.emphasized_weight())
                            .truncate()
                            .child(track.title.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(16.))
                            .text_color(theme.text_muted)
                            .truncate()
                            .child(format_artist_names(track)),
                    ),
            )
            .child(
                svg()
                    .path(play_icon)
                    .size(px(28.))
                    .text_color(theme.text_primary),
            );
        let shell = cx.entity().downgrade();
        let bar = FocusTarget::new(&self.ring, "tv-mini-bar", content)
            .rounded(px(12.))
            .on_press(move |_, cx| {
                shell
                    .update(cx, |shell, cx| shell.show_now_playing(cx))
                    .ok();
            });
        Some(
            div()
                .h(px(BAR_HEIGHT_PX))
                .flex_shrink_0()
                .px(px(48.))
                .py_3()
                .bg(theme.bg_surface)
                .child(bar),
        )
    }
}
