use std::sync::Arc;

use gpui_kit::*;

use crate::appearance::DerivedTheme;
use crate::artwork::{
    read_image_status, render_image, to_tidal_artist_image_url, to_tidal_image_url, ImageStatus,
};
use crate::pages::measure::MeasuredWidth;

pub const HERO_HEIGHT: f32 = 480.;
const FLANK_DARKENING: f32 = 0.68;
const COPIES_PER_SIDE: i32 = 3;
const FADE_START: f32 = 0.6;

#[derive(Debug, Clone, PartialEq)]
pub enum HeroKind {
    Artist,
    Album,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HeroSource {
    pub uuid: String,
    pub kind: HeroKind,
}

impl HeroSource {
    pub fn url(&self, is_high_resolution: bool) -> Option<SharedString> {
        match (&self.kind, is_high_resolution) {
            (HeroKind::Artist, false) => to_tidal_artist_image_url(&self.uuid, 160),
            (HeroKind::Artist, true) => to_tidal_artist_image_url(&self.uuid, 750),
            (HeroKind::Album, false) => to_tidal_image_url(&self.uuid, 320),
            (HeroKind::Album, true) => to_tidal_image_url(&self.uuid, 1280),
        }
    }
}

pub fn hero_sources(
    picture: Option<&str>,
    artwork_id: Option<&str>,
    album_fallback: Option<&str>,
    first_track_cover: Option<&str>,
) -> Vec<HeroSource> {
    let mut sources = Vec::new();
    let mut push = |uuid: Option<&str>, kind: HeroKind| {
        if let Some(uuid) = uuid.filter(|uuid| !uuid.is_empty()) {
            sources.push(HeroSource {
                uuid: uuid.to_string(),
                kind,
            });
        }
    };
    push(picture, HeroKind::Artist);
    push(artwork_id, HeroKind::Artist);
    push(album_fallback, HeroKind::Album);
    push(first_track_cover, HeroKind::Album);
    sources
}

pub struct HeroImage {
    pub image: Option<Arc<RenderImage>>,
    pub has_failed: bool,
}

pub fn resolve_hero_image(source: &HeroSource, window: &mut Window, cx: &mut App) -> HeroImage {
    let low = source
        .url(false)
        .map(|url| read_image_status(&url, px(HERO_HEIGHT), window, cx));
    let high = source
        .url(true)
        .map(|url| read_image_status(&url, px(HERO_HEIGHT), window, cx));
    let ready = |status: Option<ImageStatus>| match status {
        Some(ImageStatus::Ready(image)) => Some(image),
        _ => None,
    };
    let has_failed = matches!(low, Some(ImageStatus::Failed) | None);
    HeroImage {
        image: ready(high).or(ready(low)),
        has_failed,
    }
}

pub fn render_hero_background(
    image: Option<Arc<RenderImage>>,
    width: &MeasuredWidth,
    theme: &DerivedTheme,
) -> Div {
    let page_edge = theme.bg_surface;
    let base = theme.bg_base;
    let box_width = width.get().unwrap_or(1200.);
    let copy_width = HERO_HEIGHT;
    let center_left = ((box_width - copy_width) / 2.).round();
    let mut background = div()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .child(width.probe());
    if let Some(image) = image {
        background = background
            .children((-COPIES_PER_SIDE..=COPIES_PER_SIDE).map(|copy| {
                div()
                    .absolute()
                    .top_0()
                    .left(px(center_left + copy as f32 * copy_width))
                    .size(px(copy_width))
                    .child(render_image(&image).size_full().object_fit(ObjectFit::Fill))
            }))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .h_full()
                    .w(px(center_left.max(0.)))
                    .bg(rgba(0x000000).alpha(FLANK_DARKENING)),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .right_0()
                    .h_full()
                    .w(px(center_left.max(0.)))
                    .bg(rgba(0x000000).alpha(FLANK_DARKENING)),
            )
            .child(div().absolute().inset_0().bg(linear_gradient(
                180.,
                linear_color_stop(page_edge.alpha(0.), FADE_START),
                linear_color_stop(page_edge, 1.),
            )));
    }
    background
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top_0()
                .h(relative(0.5))
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(base.alpha(0.), 0.),
                    linear_color_stop(base.alpha(0.25), 1.),
                )),
        )
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(relative(0.5))
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(base.alpha(0.25), 0.),
                    linear_color_stop(base.alpha(0.85), 1.),
                )),
        )
        .child(div().absolute().inset_0().bg(linear_gradient(
            90.,
            linear_color_stop(base.alpha(0.5), 0.),
            linear_color_stop(base.alpha(0.), 1.),
        )))
}

#[cfg(test)]
mod tests {
    use super::{hero_sources, HeroKind, HeroSource};

    #[test]
    fn hero_sources_keep_the_priority_and_skip_missing_ids() {
        let sources = hero_sources(None, Some("art-1"), Some("alb-1"), Some("cov-1"));
        let uuids: Vec<&str> = sources.iter().map(|source| source.uuid.as_str()).collect();
        assert_eq!(uuids, vec!["art-1", "alb-1", "cov-1"]);
        assert_eq!(sources[0].kind, HeroKind::Artist);
        assert_eq!(sources[1].kind, HeroKind::Album);
    }

    #[test]
    fn artist_sources_use_the_artist_size_set() {
        let source = HeroSource {
            uuid: "a-b".into(),
            kind: HeroKind::Artist,
        };
        assert!(source.url(false).unwrap().ends_with("160x160.jpg"));
        assert!(source.url(true).unwrap().ends_with("750x750.jpg"));
        let album = HeroSource {
            uuid: "a-b".into(),
            kind: HeroKind::Album,
        };
        assert!(album.url(true).unwrap().ends_with("1280x1280.jpg"));
    }
}
