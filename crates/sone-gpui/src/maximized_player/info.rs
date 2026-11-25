use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use super::tiers::TierConfig;
use super::view::MaximizedView;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::collection::{HeartButton, HeartTarget};
use crate::library::{
    format_artist_names, format_display_title, render_ai_badge, render_explicit_badge,
};
use crate::menu::{AnchorButton, MenuAnchor, MenuHost, MenuTarget, TrackTarget};

impl MaximizedView {
    pub(super) fn render_track_info(
        &self,
        track: &TidalTrack,
        tier: &TierConfig,
        width: f32,
        theme: &DerivedTheme,
    ) -> impl IntoElement {
        let artist_color = if theme.is_dark {
            theme.text_muted
        } else {
            theme.text_secondary
        };
        div()
            .debug_selector(|| "maximized-info".to_string())
            .w(px(width))
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .child(
                div()
                    .max_w_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(
                        div()
                            .debug_selector(|| "maximized-title".to_string())
                            .min_w_0()
                            .text_size(px(tier.title_size))
                            .font_weight(TypeRole::TitleMedium.emphasized_weight())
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
                    .debug_selector(|| "maximized-artist".to_string())
                    .max_w_full()
                    .text_size(px(tier.artist_size))
                    .font_weight(TypeRole::BodyMedium.weight())
                    .text_color(artist_color)
                    .truncate()
                    .child(format_artist_names(track)),
            )
    }

    pub(super) fn render_track_actions(
        &self,
        track: &TidalTrack,
        tier: &TierConfig,
        theme: &DerivedTheme,
    ) -> impl IntoElement {
        let idle_color = if theme.is_dark {
            theme.text_faint
        } else {
            theme.text_secondary
        };
        let target = TrackTarget {
            track: track.clone(),
            playlist: None,
        };
        let more = AnchorButton {
            id: "maximized-more".into(),
            icon: "icons/ellipsis.svg",
            icon_size: tier.icon_size,
            padding: 0.,
            tooltip: None,
            color: idle_color,
        }
        .render(theme, move |bounds, window, cx| {
            let target = MenuTarget::Track(Box::new(target.clone()));
            MenuHost::open(target, MenuAnchor::Button(bounds), window, cx);
        });
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(HeartButton::for_maximized(
                "maximized-heart",
                HeartTarget::for_track(track),
                tier.icon_size,
            ))
            .child(more)
    }
}
