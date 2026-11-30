use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{PlayerBar, COVER_ZOOM_DURATION};
use crate::animation::{Curve, Motion, Transition};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::library::{
    collect_track_artist_refs, format_display_title, render_ai_badge, render_explicit_badge,
};
use crate::navigation::{AppView, ViewSelected};
use crate::now_playing::{resolve_source_view, Drawer};
use crate::pages::links::render_artist_links;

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
            self.cover_zoom = Transition::new(0., COVER_ZOOM_DURATION, Curve::Standard);
            return div().into_any_element();
        };
        let drawer = Drawer::global(cx);
        let now = cx.background_executor().now();
        if self.cover_zoom.is_running(now) {
            window.request_animation_frame();
        }
        let zoom_inset = COVER_ZOOM_INSET * self.cover_zoom.value(now);
        let source = player.source().cloned();
        let source_view = source
            .as_ref()
            .and_then(|source| resolve_source_view(source, Some(track.id), cx));
        let album_view = track
            .album
            .as_ref()
            .map(|album| AppView::focus_track(album.id, album.title.clone(), track.id));
        let artists = collect_track_artist_refs(track);
        let title = format_display_title(track);
        let is_explicit = track.explicit == Some(true);
        let is_ai = track.ai == Some(true);
        let hover_text = theme.text_primary;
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
                        this.cover_zoom.retarget(
                            f32::from(u8::from(*is_hovered)),
                            Motion::read(cx),
                            cx.background_executor().now(),
                        );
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
                                .zoom(1. + 2. * zoom_inset, 1. + 2. * COVER_ZOOM_INSET)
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
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .min_w_0()
                            .child(
                                div()
                                    .id("track-title")
                                    .debug_selector(|| "track-title".to_string())
                                    .min_w_0()
                                    .text_size(px(13.))
                                    .line_height(px(16.25))
                                    .font_weight(TypeRole::TitleSmall.emphasized_weight())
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
                                    .child(title),
                            )
                            .when(is_explicit, |this| this.child(render_explicit_badge(theme)))
                            .when(is_ai, |this| this.child(render_ai_badge(theme))),
                    )
                    .child(
                        render_artist_links("player-bar-artist", &artists, "", theme, cx)
                            .mt(px(2.))
                            .text_size(px(11.))
                            .font_weight(TypeRole::BodySmall.weight())
                            .text_color(theme.text_secondary),
                    )
                    .when_some(source, |this, source| {
                        let name = SharedString::from(source.name);
                        let label = div()
                            .id("track-source")
                            .debug_selector(|| "track-source".to_string())
                            .truncate()
                            .child(name);
                        let label = match source_view {
                            Some(view) => label
                                .underline()
                                .cursor_pointer()
                                .hover(move |style| style.text_color(hover_text))
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.emit(ViewSelected(view.clone()));
                                }))
                                .into_any_element(),
                            None => label.into_any_element(),
                        };
                        this.child(
                            div()
                                .mt(px(6.))
                                .flex()
                                .min_w_0()
                                .text_size(px(10.))
                                .font_weight(TypeRole::LabelSmall.weight())
                                .text_color(theme.text_faint)
                                .child(div().flex_shrink_0().child("Playing from\u{a0}"))
                                .child(label),
                        )
                    }),
            )
            .into_any_element()
    }
}
