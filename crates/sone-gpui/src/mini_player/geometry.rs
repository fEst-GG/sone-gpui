use gpui_kit::{point, px, size, Bounds, Pixels, Point, Size};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const PREFERENCE_KEY: &str = "sone.miniplayer.geometry";
pub const SHADOW_PADDING: f32 = 12.;
pub const DEFAULT_SIZE: (f32, f32) = (372., 196.);
pub const MIN_SIZE: (f32, f32) = (244., 88.);
pub const MAX_SIZE: (f32, f32) = (672., 776.);

const VISIBLE_MARGIN: f32 = 50.;
const CORNER_MARGIN_X: f32 = 40.;
const CORNER_MARGIN_Y: f32 = 100.;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Geometry {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    Narrow,
    Compact,
    Full,
}

impl Tier {
    pub fn for_height(height: f32) -> Self {
        if height < 100. {
            Self::Narrow
        } else if height < 220. {
            Self::Compact
        } else {
            Self::Full
        }
    }
}

impl Geometry {
    pub fn from_value(value: &Value) -> Option<Self> {
        serde_json::from_value(value.clone()).ok()
    }

    pub fn to_value(self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }

    pub fn from_bounds(bounds: Bounds<Pixels>) -> Self {
        Self {
            x: bounds.origin.x.into(),
            y: bounds.origin.y.into(),
            width: bounds.size.width.into(),
            height: bounds.size.height.into(),
        }
    }

    pub fn default_in(display: Bounds<Pixels>) -> Self {
        let (width, height) = DEFAULT_SIZE;
        Self {
            width,
            height,
            ..Self::corner_of(display, width, height)
        }
    }

    pub fn bounds(self) -> Bounds<Pixels> {
        let width = self.width.clamp(MIN_SIZE.0, MAX_SIZE.0);
        let height = self.height.clamp(MIN_SIZE.1, MAX_SIZE.1);
        Bounds {
            origin: point(px(self.x), px(self.y)),
            size: size(px(width), px(height)),
        }
    }

    pub fn is_visible_on(self, displays: &[Bounds<Pixels>]) -> bool {
        let bounds = self.bounds();
        let left = f32::from(bounds.origin.x);
        let top = f32::from(bounds.origin.y);
        let (right, bottom) = (
            left + f32::from(bounds.size.width),
            top + f32::from(bounds.size.height),
        );
        displays.iter().any(|display| {
            let (x, y) = (f32::from(display.origin.x), f32::from(display.origin.y));
            let (width, height) = (
                f32::from(display.size.width),
                f32::from(display.size.height),
            );
            left < x + width - VISIBLE_MARGIN
                && right > x + VISIBLE_MARGIN
                && top < y + height - VISIBLE_MARGIN
                && bottom > y + VISIBLE_MARGIN
        })
    }

    pub fn moved_to_corner_of(self, display: Bounds<Pixels>) -> Self {
        let bounds = self.bounds();
        Self {
            width: bounds.size.width.into(),
            height: bounds.size.height.into(),
            ..Self::corner_of(display, bounds.size.width.into(), bounds.size.height.into())
        }
    }

    fn corner_of(display: Bounds<Pixels>, width: f32, height: f32) -> Self {
        let origin: Point<Pixels> = display.origin;
        let extent: Size<Pixels> = display.size;
        Self {
            x: f32::from(origin.x) + f32::from(extent.width) - width - CORNER_MARGIN_X,
            y: f32::from(origin.y) + f32::from(extent.height) - height - CORNER_MARGIN_Y,
            width,
            height,
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{point, px, size, Bounds};
    use serde_json::json;

    use super::{Geometry, Tier};

    fn display() -> Bounds<gpui_kit::Pixels> {
        Bounds {
            origin: point(px(0.), px(0.)),
            size: size(px(1920.), px(1080.)),
        }
    }

    #[test]
    fn the_tier_follows_the_height_at_100_and_220() {
        let tiers = [99.9, 100., 219.9, 220.].map(Tier::for_height);
        assert_eq!(
            tiers,
            [Tier::Narrow, Tier::Compact, Tier::Compact, Tier::Full]
        );
    }

    #[test]
    fn a_saved_geometry_reads_in_the_format_of_the_web_app() {
        let value = json!({ "x": 10, "y": 20, "width": 300, "height": 150 });
        let geometry = Geometry::from_value(&value).unwrap();
        assert_eq!(
            geometry.to_value(),
            json!({ "x": 10.0, "y": 20.0, "width": 300.0, "height": 150.0 })
        );
        assert!(
            Geometry::from_value(&json!({ "x": 10, "y": "a", "width": 3, "height": 4 })).is_none()
        );
        assert!(Geometry::from_value(&json!(null)).is_none());
    }

    #[test]
    fn a_size_outside_the_limits_is_clamped() {
        let geometry = Geometry {
            x: 0.,
            y: 0.,
            width: 100.,
            height: 2000.,
        };
        let bounds = geometry.bounds();
        assert_eq!(f32::from(bounds.size.width), 244.);
        assert_eq!(f32::from(bounds.size.height), 776.);
    }

    #[test]
    fn a_window_with_less_than_50_pixels_on_a_display_is_off_screen() {
        let on = Geometry {
            x: 1000.,
            y: 500.,
            width: 372.,
            height: 196.,
        };
        let off = Geometry {
            x: 1890.,
            y: 500.,
            width: 372.,
            height: 196.,
        };
        let far = Geometry {
            x: 5000.,
            y: 500.,
            width: 372.,
            height: 196.,
        };
        assert!(on.is_visible_on(&[display()]));
        assert!(!off.is_visible_on(&[display()]));
        assert!(!far.is_visible_on(&[display()]));
    }

    #[test]
    fn an_off_screen_window_moves_to_the_bottom_right_corner() {
        let far = Geometry {
            x: 5000.,
            y: 500.,
            width: 372.,
            height: 196.,
        };
        let moved = far.moved_to_corner_of(display());
        assert_eq!(
            (moved.x, moved.y),
            (1920. - 372. - 40., 1080. - 196. - 100.)
        );
        assert_eq!(Geometry::default_in(display()), moved);
    }
}
