use gpui_kit::*;

pub fn cover_glow() -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: hsla(0., 0., 0., 0.55),
        offset: point(px(0.), px(16.)),
        blur_radius: px(48.),
        spread_radius: px(8.),
        inset: false,
    }]
}
