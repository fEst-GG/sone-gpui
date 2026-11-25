use gpui_kit::{rgb, rgba, Rgba};
use tidal_client::tidal_api::TidalTrack;

use crate::now_playing::parse_vibrant_color;

const DARK_LUMINANCE_LIMIT: f32 = 0.6;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VibrantColors {
    pub base: Rgba,
    pub tint: Rgba,
    pub overlay: Rgba,
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub text_muted: Rgba,
    pub is_dark: bool,
}

impl VibrantColors {
    pub fn for_track(track: Option<&TidalTrack>) -> Self {
        let vibrant = track
            .and_then(|track| track.album.as_ref())
            .and_then(|album| album.vibrant_color.as_deref())
            .and_then(parse_vibrant_color);
        let (tint, is_dark) = match vibrant {
            Some(color) => {
                let luminance =
                    (color.r.max(color.g).max(color.b) + color.r.min(color.g).min(color.b)) / 2.;
                (color.alpha(0.3), luminance < DARK_LUMINANCE_LIMIT)
            }
            None => (rgba(0x1a1a1a4d), true),
        };
        Self {
            base: rgb(0x0a0a0a),
            tint,
            overlay: rgba(0x000000).alpha(if is_dark { 0.15 } else { 0.05 }),
            text_primary: rgb(0xffffff),
            text_secondary: rgb(0xffffff).alpha(0.7),
            text_muted: rgb(0xffffff).alpha(0.5),
            is_dark,
        }
    }
}

pub fn blend(from: Rgba, to: Rgba, progress: f32) -> Rgba {
    let mix = |from: f32, to: f32| from + (to - from) * progress;
    Rgba {
        r: mix(from.r, to.r),
        g: mix(from.g, to.g),
        b: mix(from.b, to.b),
        a: mix(from.a, to.a),
    }
}

#[cfg(test)]
mod tests {
    use tidal_client::tidal_api::TidalTrack;

    use super::VibrantColors;

    fn track_with(color: Option<&str>) -> TidalTrack {
        serde_json::from_value(serde_json::json!({
            "id": 1,
            "title": "t",
            "duration": 10,
            "album": { "id": 1, "title": "a", "vibrantColor": color },
        }))
        .unwrap()
    }

    #[test]
    fn a_light_vibrant_color_makes_a_light_scheme_and_a_missing_one_a_dark_scheme() {
        assert!(!VibrantColors::for_track(Some(&track_with(Some("#ffee88")))).is_dark);
        assert!(VibrantColors::for_track(Some(&track_with(Some("#224488")))).is_dark);
        assert!(VibrantColors::for_track(Some(&track_with(Some("nope")))).is_dark);
        assert!(VibrantColors::for_track(None).is_dark);
    }

    #[test]
    fn the_tint_is_the_vibrant_color_at_30_percent() {
        let colors = VibrantColors::for_track(Some(&track_with(Some("#ff0000"))));
        assert_eq!(colors.tint.a, 0.3);
        assert_eq!(colors.tint.r, 1.);
    }
}
