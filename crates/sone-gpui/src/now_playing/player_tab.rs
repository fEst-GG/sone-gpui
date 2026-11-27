use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::collection::{HeartButton, HeartTarget};
use crate::library::{
    collect_track_artist_refs, format_display_title, render_ai_badge, render_explicit_badge,
    track_cover_id,
};
use crate::navigation::{AppView, ViewSelected};
use crate::pages::links::render_artist_links;
use crate::pages::measure::MeasuredSize;
use crate::playback::Player;
use crate::player_bar::quality_badge::{render_quality_badge, resolve_quality_badge};
use crate::player_bar::{TransportControls, TransportStyle, VolumeSlider};

const PADDING: f32 = 24.;
const SECTION_GAP: f32 = 16.;
const INFO_HEIGHT: f32 = 44.;
const TRANSPORT_HEIGHT: f32 = 77.;
const FOOTER_HEIGHT: f32 = 32.;
const MIN_COVER_SIZE: f32 = 96.;
const VOLUME_WIDTH: f32 = 160.;

pub(super) fn fit_cover_size(width: f32, height: f32) -> f32 {
    let fixed = INFO_HEIGHT + TRANSPORT_HEIGHT + FOOTER_HEIGHT + 3. * SECTION_GAP;
    (width - 2. * PADDING)
        .min(height - 2. * PADDING - fixed - SECTION_GAP)
        .floor()
        .max(MIN_COVER_SIZE)
}

pub struct PlayerTabView {
    player: Entity<Player>,
    transport: Entity<TransportControls>,
    volume: Entity<VolumeSlider>,
    size: MeasuredSize,
    _player_observation: Subscription,
}

impl EventEmitter<ViewSelected> for PlayerTabView {}

impl PlayerTabView {
    pub fn new(player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        Self {
            transport: cx
                .new(|cx| TransportControls::new(player.clone(), TransportStyle::MOBILE, cx)),
            volume: cx.new(|cx| VolumeSlider::new(player.clone(), VOLUME_WIDTH, cx)),
            size: MeasuredSize::default(),
            _player_observation: cx.observe(&player, |_, _, cx| cx.notify()),
            player,
        }
    }

    fn render_info(
        &self,
        track: &TidalTrack,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let album_view = track
            .album
            .as_ref()
            .map(|album| AppView::focus_track(album.id, album.title.clone(), track.id));
        let artists = collect_track_artist_refs(track);
        div()
            .w_full()
            .h(px(INFO_HEIGHT))
            .flex()
            .items_center()
            .gap_3()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .min_w_0()
                            .child(
                                div()
                                    .id("player-tab-title")
                                    .debug_selector(|| "player-tab-title".to_string())
                                    .min_w_0()
                                    .text_size(px(18.))
                                    .line_height(px(26.))
                                    .font_weight(TypeRole::TitleMedium.emphasized_weight())
                                    .text_color(theme.text_primary)
                                    .truncate()
                                    .when(album_view.is_some(), |this| {
                                        this.cursor_pointer().hover(|style| style.underline())
                                    })
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        if let Some(view) = album_view.clone() {
                                            cx.emit(ViewSelected(view));
                                        }
                                    }))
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
                        render_artist_links("player-tab-artist", &artists, "", theme, cx)
                            .text_size(px(14.))
                            .line_height(px(18.))
                            .font_weight(TypeRole::BodyMedium.weight())
                            .text_color(theme.text_muted),
                    ),
            )
            .child(HeartButton::for_player_bar(
                "player-tab-heart",
                HeartTarget::for_track(track),
            ))
    }
}

impl Render for PlayerTabView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let player = self.player.read(cx);
        let Some(track) = player.current_track().cloned() else {
            return div().into_any_element();
        };
        let badge = resolve_quality_badge(player.stream_info(), track.audio_quality.as_deref());
        let cover_size = self
            .size
            .get()
            .map(|size| fit_cover_size(size.width.into(), size.height.into()));
        let cover_url = track_cover_id(&track).and_then(|id| to_tidal_image_url(id, 640));
        div()
            .id("player-tab")
            .debug_selector(|| "player-tab".to_string())
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(SECTION_GAP))
            .p(px(PADDING))
            .overflow_y_scroll()
            .child(self.size.probe())
            .when_some(cover_size, |this, size| {
                this.child(
                    div()
                        .debug_selector(|| "player-tab-cover".to_string())
                        .size(px(size))
                        .flex_shrink_0()
                        .rounded_lg()
                        .overflow_hidden()
                        .bg(theme.bg_surface_hover)
                        .child(TidalImage::new(cover_url, ImageKind::Album).rounded(px(8.))),
                )
            })
            .child(self.render_info(&track, &theme, cx))
            .child(self.transport.clone())
            .child(
                div()
                    .w_full()
                    .h(px(FOOTER_HEIGHT))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(self.volume.clone())
                    .children(badge.map(|badge| render_quality_badge(&badge, &theme))),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::fit_cover_size;

    #[test]
    fn the_cover_is_the_largest_square_that_fits_the_width_and_the_height_left_by_the_controls() {
        assert_eq!(fit_cover_size(420., 2000.), 372.);
        assert_eq!(fit_cover_size(2000., 570.), 305.);
        assert_eq!(fit_cover_size(100., 100.), 96.);
    }
}
