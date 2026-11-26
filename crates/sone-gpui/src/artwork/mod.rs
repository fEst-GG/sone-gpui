mod backdrop;
mod cache;
#[cfg(test)]
mod cache_tests;
mod cached_artwork;
mod cover_side;
mod decode;
mod disk_cache;
#[cfg(test)]
mod disk_cache_tests;
mod downscale;
mod loader;
mod lookup;
#[cfg(test)]
pub(crate) mod pipeline_tests;
mod player_backdrop;
mod png;
mod usage;

use std::sync::Arc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::DerivedTheme;

pub use backdrop::lookup_backdrop;
pub use cache::{clear_images, ArtworkCache};
use cached_artwork::Artwork;
use cover_side::CoverSide;
pub use disk_cache::ImageDiskCache;
pub use player_backdrop::lookup_player_backdrop;
pub use png::encode_rgba_png;

pub fn to_tidal_image_url(id: &str, size: u32) -> Option<SharedString> {
    if id.is_empty() {
        return None;
    }
    if id.starts_with("http") {
        return Some(id.to_string().into());
    }
    let snapped_size = match size {
        0..=160 => 160,
        161..=320 => 320,
        321..=640 => 640,
        _ => 1280,
    };
    let path = id.replace('-', "/");
    Some(
        format!("https://resources.tidal.com/images/{path}/{snapped_size}x{snapped_size}.jpg")
            .into(),
    )
}

pub fn to_tidal_artist_image_url(id: &str, size: u32) -> Option<SharedString> {
    if id.is_empty() {
        return None;
    }
    if id.starts_with("http") {
        return Some(id.to_string().into());
    }
    let snapped_size = match size {
        0..=160 => 160,
        161..=480 => 320,
        _ => 750,
    };
    let path = id.replace('-', "/");
    Some(
        format!("https://resources.tidal.com/images/{path}/{snapped_size}x{snapped_size}.jpg")
            .into(),
    )
}

pub fn to_tidal_promo_image_url(id: &str) -> Option<SharedString> {
    if id.is_empty() {
        return None;
    }
    if id.starts_with("http") {
        return Some(id.to_string().into());
    }
    let path = id.replace('-', "/");
    Some(format!("https://resources.tidal.com/images/{path}/550x400.jpg").into())
}

pub enum ImageStatus {
    Pending,
    Ready(Arc<RenderImage>),
    Failed,
}

pub fn read_image_status(
    url: &SharedString,
    length: Pixels,
    window: &mut Window,
    cx: &mut App,
) -> ImageStatus {
    let side = CoverSide::for_length(length, window);
    match ArtworkCache::use_in_frame(url, side, window, cx) {
        Artwork::Pending => ImageStatus::Pending,
        Artwork::Ready(image) => ImageStatus::Ready(image),
        Artwork::Unavailable => ImageStatus::Failed,
    }
}

pub fn render_image(image: &Arc<RenderImage>) -> Img {
    let image = image.clone();
    img(move |window: &mut Window, cx: &mut App| {
        ArtworkCache::mark_painted(&image, window, cx);
        Some(Ok(image.clone()))
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    Album,
    Playlist,
    Artist,
    Folder,
}

#[derive(IntoElement)]
pub struct TidalImage {
    url: Option<SharedString>,
    kind: ImageKind,
    corners: Option<Corners<Pixels>>,
    zoom_headroom: f32,
}

pub fn left_corners(radius: Pixels) -> Corners<Pixels> {
    Corners {
        top_left: radius,
        top_right: px(0.),
        bottom_left: radius,
        bottom_right: px(0.),
    }
}

pub fn round_corners<E: Styled>(element: E, corners: Corners<Pixels>) -> E {
    element
        .rounded_tl(corners.top_left)
        .rounded_tr(corners.top_right)
        .rounded_bl(corners.bottom_left)
        .rounded_br(corners.bottom_right)
}

impl TidalImage {
    pub fn new(url: Option<SharedString>, kind: ImageKind) -> Self {
        Self {
            url,
            kind,
            corners: None,
            zoom_headroom: 1.,
        }
    }

    pub fn rounded(mut self, radius: Pixels) -> Self {
        self.corners = Some(Corners::all(radius));
        self
    }

    pub fn rounded_left(mut self, radius: Pixels) -> Self {
        self.corners = Some(left_corners(radius));
        self
    }

    pub fn zoom(mut self, current: f32, max: f32) -> Self {
        self.zoom_headroom = max / current;
        self
    }

    pub fn circle(self) -> Self {
        self.rounded(px(9999.))
    }
}

impl RenderOnce for TidalImage {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let corners = self.corners;
        let frame = div()
            .relative()
            .size_full()
            .overflow_hidden()
            .map(|this| match corners {
                Some(corners) => round_corners(this, corners),
                None => this,
            });
        let zoom_headroom = self.zoom_headroom;
        let icon = match self.kind {
            ImageKind::Album => "icons/list-music.svg",
            ImageKind::Playlist => "icons/play.svg",
            ImageKind::Artist => "icons/user.svg",
            ImageKind::Folder => "icons/folder-open.svg",
        };
        let cached_artwork = match &self.url {
            Some(url) => cx.global::<ArtworkCache>().peek(url),
            None => None,
        };
        let is_ready = matches!(cached_artwork, Some(Artwork::Ready(_)));
        let is_unavailable =
            self.url.is_none() || matches!(cached_artwork, Some(Artwork::Unavailable));
        frame
            .when(!is_ready && !is_unavailable, |this| {
                this.bg(theme.bg_surface_hover)
            })
            .when(is_unavailable, |this| {
                this.flex()
                    .items_center()
                    .justify_center()
                    .bg(linear_gradient(
                        135.,
                        linear_color_stop(theme.bg_button, 0.),
                        linear_color_stop(theme.bg_surface, 1.),
                    ))
                    .child(svg().path(icon).size(px(24.)).text_color(rgb(GRAY_600)))
            })
            .when_some(self.url, |this, url| {
                this.child(render_cover(
                    url,
                    zoom_headroom,
                    corners.unwrap_or_default(),
                ))
            })
    }
}

fn render_cover(
    url: SharedString,
    zoom_headroom: f32,
    corners: Corners<Pixels>,
) -> impl IntoElement {
    canvas(
        move |bounds, window, cx| {
            let viewport = Bounds {
                origin: Point::default(),
                size: window.viewport_size(),
            };
            let is_near = bounds.intersects(&viewport.dilate(PRELOAD_DISTANCE));
            let length = bounds.size.width.max(bounds.size.height) * zoom_headroom;
            let side = CoverSide::for_length(length, window);
            is_near.then(|| ArtworkCache::use_in_frame(&url, side, window, cx))
        },
        move |bounds, artwork, window, cx| {
            let Some(Artwork::Ready(image)) = artwork else {
                return;
            };
            ArtworkCache::mark_painted(&image, window, cx);
            let image_bounds = ObjectFit::Cover.get_bounds(bounds, image.size(0));
            if let Err(e) = window.paint_image(bounds, image_bounds, corners, image, 0, false) {
                log::warn!("[artwork] a cover was not painted: {e}");
            }
        },
    )
    .absolute()
    .inset_0()
}

const PRELOAD_DISTANCE: Pixels = px(320.);
const GRAY_600: u32 = 0x4a5565;

#[cfg(test)]
mod tests {
    use super::to_tidal_image_url;

    #[test]
    fn cover_ids_become_resource_urls_at_the_nearest_size() {
        assert_eq!(
            to_tidal_image_url("ab-cd-ef", 80).unwrap().as_ref(),
            "https://resources.tidal.com/images/ab/cd/ef/160x160.jpg"
        );
        assert_eq!(
            to_tidal_image_url("ab-cd", 161).unwrap().as_ref(),
            "https://resources.tidal.com/images/ab/cd/320x320.jpg"
        );
        assert_eq!(
            to_tidal_image_url("ab", 641).unwrap().as_ref(),
            "https://resources.tidal.com/images/ab/1280x1280.jpg"
        );
    }

    #[test]
    fn full_urls_pass_through_and_empty_ids_have_no_url() {
        assert_eq!(
            to_tidal_image_url("https://example.com/a.jpg", 160)
                .unwrap()
                .as_ref(),
            "https://example.com/a.jpg"
        );
        assert!(to_tidal_image_url("", 160).is_none());
    }
}
