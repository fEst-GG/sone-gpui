use gpui_kit::{px, size, Bounds, Pixels, Size};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const PREFERENCE_KEY: &str = "sone.miniplayer.geometry";
pub const SHADOW_PADDING: f32 = 12.;
pub const DEFAULT_SIZE: (f32, f32) = (370., 195.);
pub const MIN_SIZE: (f32, f32) = (244., 88.);
pub const MAX_SIZE: (f32, f32) = (672., 776.);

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

    pub fn size(self) -> Size<Pixels> {
        let width = self.width.clamp(MIN_SIZE.0, MAX_SIZE.0);
        let height = self.height.clamp(MIN_SIZE.1, MAX_SIZE.1);
        size(px(width), px(height))
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{px, size};
    use serde_json::json;

    use super::{Geometry, Tier};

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
        assert_eq!(geometry.size(), size(px(244.), px(776.)));
    }
}
