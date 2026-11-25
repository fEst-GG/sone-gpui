use gpui_kit::Rgba;

pub fn blend_colors(from: Rgba, to: Rgba, progress: f32) -> Rgba {
    let mix = |from: f32, to: f32| from + (to - from) * progress;
    Rgba {
        r: mix(from.r, to.r),
        g: mix(from.g, to.g),
        b: mix(from.b, to.b),
        a: mix(from.a, to.a),
    }
}
