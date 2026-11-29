use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::animation::{Curve, Motion};
use crate::appearance::DerivedTheme;
use crate::artwork::{
    read_image_status, render_image, to_tidal_image_url, ImageKind, ImageStatus, TidalImage,
};

const FADE_DURATION: Duration = Duration::from_millis(700);
const SHADOW_ALPHA: f32 = 0.6;

#[derive(Default)]
pub struct CoverLayers {
    cover_id: Option<String>,
    low: Option<Arc<RenderImage>>,
    high: Option<(Arc<RenderImage>, Instant)>,
    motion: Motion,
}

impl CoverLayers {
    pub fn update(
        &mut self,
        cover_id: Option<&str>,
        low: Option<Arc<RenderImage>>,
        high: Option<Arc<RenderImage>>,
        motion: Motion,
        now: Instant,
    ) {
        self.motion = motion;
        if self.cover_id.as_deref() != cover_id {
            self.cover_id = cover_id.map(str::to_string);
            self.high = None;
        }
        match (cover_id, low) {
            (None, _) => self.low = None,
            (Some(_), Some(low)) => self.low = Some(low),
            (Some(_), None) => {}
        }
        if let Some(high) = high {
            let shown_at = self.high.as_ref().map_or(now, |(_, shown_at)| *shown_at);
            self.high = Some((high, shown_at));
        }
    }

    pub fn is_high_shown(&self) -> bool {
        self.high.is_some()
    }

    pub fn high_opacity(&self, now: Instant) -> f32 {
        let Some((_, shown_at)) = &self.high else {
            return 0.;
        };
        let elapsed = now.saturating_duration_since(*shown_at);
        self.motion
            .timing(FADE_DURATION, Curve::Decelerate)
            .progress(elapsed)
    }

    pub fn is_fading(&self, now: Instant) -> bool {
        self.high.as_ref().is_some_and(|(_, shown_at)| {
            now.saturating_duration_since(*shown_at) < self.motion.scale(FADE_DURATION)
        })
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

pub fn read_layers(
    layers: &mut CoverLayers,
    cover_id: Option<&str>,
    cover_size: f32,
    now: Instant,
    window: &mut Window,
    cx: &mut App,
) {
    let mut read = |size: u32| {
        let url = cover_id.and_then(|id| to_tidal_image_url(id, size))?;
        match read_image_status(&url, px(cover_size), window, cx) {
            ImageStatus::Ready(image) => Some(image),
            ImageStatus::Pending | ImageStatus::Failed => None,
        }
    };
    let (low, high) = (read(160), read(1280));
    layers.update(cover_id, low, high, Motion::read(cx), now);
}

fn render_cover_image(image: &Arc<RenderImage>) -> Img {
    render_image(image)
        .size_full()
        .rounded_lg()
        .object_fit(ObjectFit::Cover)
}

pub fn render_cover(
    layers: &CoverLayers,
    size: f32,
    theme: &DerivedTheme,
    now: Instant,
) -> impl IntoElement {
    let high_opacity = layers.high_opacity(now);
    let low = match &layers.low {
        Some(image) => render_cover_image(image).into_any_element(),
        None => TidalImage::new(None, ImageKind::Album)
            .rounded(px(8.))
            .into_any_element(),
    };
    let shadow = BoxShadow {
        color: hsla(0., 0., 0., SHADOW_ALPHA),
        offset: point(px(0.), px(25.)),
        blur_radius: px(50.),
        spread_radius: px(-12.),
        inset: false,
    };
    div()
        .debug_selector(|| "maximized-cover".to_string())
        .size(px(size))
        .flex_shrink_0()
        .rounded_lg()
        .bg(theme.bg_surface_hover)
        .when(!layers.is_high_shown(), |this| this.shadow(vec![shadow]))
        .child(
            div()
                .relative()
                .size_full()
                .rounded_lg()
                .overflow_hidden()
                .child(low)
                .children(layers.high.as_ref().map(|(image, _)| {
                    render_cover_image(image)
                        .absolute()
                        .inset_0()
                        .opacity(high_opacity)
                })),
        )
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use gpui_kit::{rems, RenderImage, Styled};

    use super::{render_cover_image, CoverLayers};
    use crate::animation::Motion;

    fn make_image() -> Arc<RenderImage> {
        Arc::new(RenderImage::new(Vec::new()))
    }

    #[test]
    fn the_previous_low_cover_stays_until_the_next_one_is_ready() {
        let (old, new) = (make_image(), make_image());
        let mut layers = CoverLayers::default();
        let now = Instant::now();
        layers.update(Some("a"), Some(old.clone()), None, Motion::default(), now);
        layers.update(Some("b"), None, None, Motion::default(), now);
        assert!(Arc::ptr_eq(layers.low.as_ref().unwrap(), &old));
        layers.update(Some("b"), Some(new.clone()), None, Motion::default(), now);
        assert!(Arc::ptr_eq(layers.low.as_ref().unwrap(), &new));
    }

    #[test]
    fn a_cover_change_drops_the_high_cover_and_the_next_one_fades_in_over_700_ms() {
        let mut layers = CoverLayers::default();
        let start = Instant::now();
        layers.update(
            Some("a"),
            Some(make_image()),
            Some(make_image()),
            Motion::default(),
            start,
        );
        assert!(layers.is_high_shown());
        assert!(layers.high_opacity(start) < 0.001);
        assert!(layers.is_fading(start));
        let done = start + Duration::from_millis(700);
        assert!(layers.high_opacity(done) > 0.999);
        assert!(!layers.is_fading(done));

        layers.update(Some("b"), Some(make_image()), None, Motion::default(), done);
        assert!(!layers.is_high_shown());
        assert_eq!(layers.high_opacity(done), 0.);
    }

    #[test]
    fn a_larger_high_cover_of_the_same_track_replaces_the_smaller_without_a_second_fade() {
        let (smaller_image, larger_image) = (make_image(), make_image());
        let mut layers = CoverLayers::default();
        let start = Instant::now();
        layers.update(
            Some("a"),
            None,
            Some(smaller_image),
            Motion::default(),
            start,
        );
        let done = start + Duration::from_millis(700);
        layers.update(
            Some("a"),
            None,
            Some(larger_image.clone()),
            Motion::default(),
            done,
        );
        assert!(Arc::ptr_eq(&layers.high.as_ref().unwrap().0, &larger_image));
        assert!(!layers.is_fading(done));
    }

    #[test]
    fn a_track_without_a_cover_shows_no_cover() {
        let mut layers = CoverLayers::default();
        let now = Instant::now();
        layers.update(
            Some("a"),
            Some(make_image()),
            Some(make_image()),
            Motion::default(),
            now,
        );
        layers.update(None, None, None, Motion::default(), now);
        assert!(layers.low.is_none());
        assert!(!layers.is_high_shown());
    }

    #[test]
    fn both_cover_layers_have_rounded_corners() {
        let mut image = render_cover_image(&make_image());
        let radii = &image.style().corner_radii;
        for corner in [
            radii.top_left,
            radii.top_right,
            radii.bottom_left,
            radii.bottom_right,
        ] {
            assert_eq!(corner, Some(rems(0.5).into()));
        }
    }
}
