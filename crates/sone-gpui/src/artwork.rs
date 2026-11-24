use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::DerivedTheme;
use crate::backend::AppState;

const RETRY_DELAY: Duration = Duration::from_secs(30);

#[derive(Clone)]
enum Artwork {
    Pending,
    Ready(Arc<Image>),
    Unavailable { retry_at: Instant },
}

#[derive(Default)]
pub struct ArtworkCache {
    entries: HashMap<SharedString, Artwork>,
}

impl Global for ArtworkCache {}

impl ArtworkCache {
    fn lookup(url: &SharedString, cx: &mut App) -> Artwork {
        match cx.global::<Self>().entries.get(url) {
            Some(Artwork::Unavailable { retry_at }) if Instant::now() >= *retry_at => {}
            Some(artwork) => return artwork.clone(),
            None => {}
        }
        cx.global_mut::<Self>()
            .entries
            .insert(url.clone(), Artwork::Pending);
        let state = AppState::global(cx);
        let http = state.http.clone();
        let request_url = url.to_string();
        let bytes = state.spawn(async move {
            let client = http.client().map_err(|e| e.cause)?;
            let response = client
                .get(&request_url)
                .send()
                .await
                .and_then(|response| response.error_for_status())
                .map_err(|e| e.to_string())?;
            let bytes = response.bytes().await.map_err(|e| e.to_string())?;
            Ok::<_, String>(bytes.to_vec())
        });
        let url = url.clone();
        cx.spawn(async move |cx| {
            let artwork = match bytes.await.and_then(|result| result) {
                Ok(bytes) => Artwork::Ready(Arc::new(Image::from_bytes(
                    detect_image_format(&bytes),
                    bytes,
                ))),
                Err(message) => {
                    log::warn!("[artwork] {url}: {message}");
                    Artwork::Unavailable {
                        retry_at: Instant::now() + RETRY_DELAY,
                    }
                }
            };
            cx.update(|cx| {
                cx.global_mut::<Self>().entries.insert(url, artwork);
                cx.refresh_windows();
            });
        })
        .detach();
        Artwork::Pending
    }
}

fn detect_image_format(bytes: &[u8]) -> ImageFormat {
    if bytes.starts_with(b"\x89PNG") {
        ImageFormat::Png
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        ImageFormat::Webp
    } else {
        ImageFormat::Jpeg
    }
}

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

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    Album,
    Playlist,
    Artist,
}

#[derive(IntoElement)]
pub struct TidalImage {
    url: Option<SharedString>,
    kind: ImageKind,
    radius: Option<Pixels>,
}

impl TidalImage {
    pub fn new(url: Option<SharedString>, kind: ImageKind) -> Self {
        Self {
            url,
            kind,
            radius: None,
        }
    }

    pub fn rounded(mut self, radius: Pixels) -> Self {
        self.radius = Some(radius);
        self
    }

    pub fn circle(self) -> Self {
        self.rounded(px(9999.))
    }
}

impl RenderOnce for TidalImage {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let artwork = match &self.url {
            Some(url) => ArtworkCache::lookup(url, cx),
            None => Artwork::Unavailable {
                retry_at: Instant::now(),
            },
        };
        let radius = self.radius;
        let frame = div()
            .size_full()
            .overflow_hidden()
            .when_some(radius, |this, radius| this.rounded(radius));
        match artwork {
            Artwork::Ready(image) => frame.child(
                img(image)
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .when_some(radius, |this, radius| this.rounded(radius)),
            ),
            Artwork::Pending => frame.bg(theme.bg_surface_hover),
            Artwork::Unavailable { .. } => {
                let icon = match self.kind {
                    ImageKind::Album => "icons/list-music.svg",
                    ImageKind::Playlist => "icons/play.svg",
                    ImageKind::Artist => "icons/user.svg",
                };
                frame
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(linear_gradient(
                        135.,
                        linear_color_stop(theme.bg_button, 0.),
                        linear_color_stop(theme.bg_surface, 1.),
                    ))
                    .child(svg().path(icon).size(px(24.)).text_color(rgb(GRAY_600)))
            }
        }
    }
}

const GRAY_600: u32 = 0x4a5565;

#[cfg(test)]
mod tests {
    use super::{detect_image_format, to_tidal_image_url};
    use gpui_kit::ImageFormat;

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

    #[test]
    fn the_image_format_comes_from_the_bytes() {
        assert_eq!(detect_image_format(b"\x89PNG\r\n\x1a\n"), ImageFormat::Png);
        assert_eq!(
            detect_image_format(b"RIFF\0\0\0\0WEBPVP8 "),
            ImageFormat::Webp
        );
        assert_eq!(
            detect_image_format(&[0xff, 0xd8, 0xff, 0xe0]),
            ImageFormat::Jpeg
        );
    }
}
