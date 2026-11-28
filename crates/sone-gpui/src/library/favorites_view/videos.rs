use gpui_kit::*;
use tidal_client::tidal_api::{FavoriteKind, TidalTrack};

use super::{FavoritesView, TrackMatch};
use crate::appearance::{DerivedTheme, TypeRole, SCROLLBAR_WIDTH};
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::collection::toggle_favorite;
use crate::library::track_list::{format_artist_names, render_page_column, PAGE_MAX_WIDTH};
use crate::menu::{MediaTarget, MenuAnchor, MenuHost, MenuTarget};
use crate::pages::page::page_side_padding;
use crate::video::VideoPlayer;

const CARD_PADDING: f32 = 12.;
const CARD_GAP: f32 = 20.;
const CARD_TEXT_HEIGHT: f32 = 54.;
const COLUMN_BREAKPOINTS: [(f32, usize); 5] =
    [(1280., 6), (1024., 5), (768., 4), (512., 3), (384., 2)];

fn count_columns(width: f32) -> usize {
    COLUMN_BREAKPOINTS
        .iter()
        .find(|(min_width, _)| width >= *min_width)
        .map_or(1, |(_, count)| *count)
}

impl FavoritesView {
    fn grid_width(&self, cx: &App) -> f32 {
        (f32::from(self.content_width.get()) - SCROLLBAR_WIDTH).min(PAGE_MAX_WIDTH)
            - 2. * f32::from(page_side_padding(cx))
    }

    pub(super) fn video_column_count(&self, cx: &App) -> usize {
        count_columns(self.grid_width(cx))
    }

    fn measure_card_width(&self, cx: &App) -> f32 {
        let count = self.video_column_count(cx) as f32;
        ((self.grid_width(cx) - CARD_GAP * (count - 1.)) / count).max(0.)
    }

    fn image_height(&self, cx: &App) -> f32 {
        (self.measure_card_width(cx) - 2. * CARD_PADDING).max(0.) * 9. / 16.
    }

    pub(super) fn video_row_height(&self, cx: &App) -> f32 {
        self.image_height(cx) + 2. * CARD_PADDING + CARD_TEXT_HEIGHT + CARD_GAP
    }

    pub(super) fn render_video_row(
        &self,
        row: &[TrackMatch],
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let cards: Vec<Stateful<Div>> = row
            .iter()
            .filter_map(|video| self.videos.tracks.get(video.position))
            .map(|video| self.render_video_card(video, theme, cx))
            .collect();
        render_page_column()
            .px(page_side_padding(cx))
            .flex()
            .gap(px(CARD_GAP))
            .children(cards)
            .into_any_element()
    }

    fn render_video_card(
        &self,
        video: &TidalTrack,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let hover_bg = theme.bg_surface_hover;
        let group = SharedString::from(format!("video-{}", video.id));
        let video_id = video.id.to_string();
        let menu_video = video.clone();
        let card_video = video.clone();
        let image_url = video
            .image_id
            .as_deref()
            .and_then(|id| to_tidal_image_url(id, 640));
        div()
            .id(group.clone())
            .debug_selector(|| format!("video-card-{}", video.id))
            .group(group.clone())
            .w(px(self.measure_card_width(cx)))
            .p(px(CARD_PADDING))
            .rounded_lg()
            .bg(theme.bg_elevated)
            .cursor_pointer()
            .hover(move |style| style.bg(hover_bg))
            .on_click(move |_, _, cx| VideoPlayer::open_global(card_video.clone(), cx))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |_, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    let target =
                        MenuTarget::Media(MediaTarget::Video(Box::new(menu_video.clone())));
                    MenuHost::open(target, MenuAnchor::Cursor(event.position), window, cx);
                }),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(self.image_height(cx)))
                    .mb_3()
                    .rounded_md()
                    .overflow_hidden()
                    .bg(theme.bg_surface_hover)
                    .child(TidalImage::new(image_url, ImageKind::Album).rounded(px(6.)))
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded_md()
                            .bg(black().opacity(0.2))
                            .invisible()
                            .group_hover(group.clone(), |style| style.visible()),
                    )
                    .child(render_video_heart(video_id, group, theme)),
            )
            .child(
                div()
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .font_weight(TypeRole::TitleSmall.emphasized_weight())
                    .text_color(theme.text_primary)
                    .truncate()
                    .child(video.title.clone()),
            )
            .child(
                div()
                    .mt_1()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(theme.text_muted)
                    .truncate()
                    .child(format_artist_names(video)),
            )
    }
}

fn render_video_heart(
    video_id: String,
    group: SharedString,
    theme: &DerivedTheme,
) -> impl IntoElement {
    div()
        .id("video-heart")
        .debug_selector(|| format!("video-heart-{video_id}"))
        .absolute()
        .bottom_2()
        .right_2()
        .size(px(32.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(black().opacity(0.5))
        .cursor_pointer()
        .hover(|style| style.bg(black().opacity(0.7)))
        .invisible()
        .group_hover(group, |style| style.visible())
        .child(
            svg()
                .path("icons/heart-filled.svg")
                .size(px(16.))
                .text_color(theme.accent),
        )
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            toggle_favorite(
                FavoriteKind::Video,
                &video_id,
                None,
                "Failed to update favorite videos",
                cx,
            );
        })
}

#[cfg(test)]
mod tests {
    use super::count_columns;

    #[test]
    fn the_grid_gains_columns_with_its_width() {
        for (width, count) in [
            (300., 1),
            (384., 2),
            (600., 3),
            (800., 4),
            (1100., 5),
            (1456., 6),
        ] {
            assert_eq!(count_columns(width), count, "{width}");
        }
    }
}
