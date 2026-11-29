fn evaluate_bezier(parameter: f32, first: f32, second: f32) -> f32 {
    let inverse = 1. - parameter;
    3. * inverse * inverse * parameter * first
        + 3. * inverse * parameter * parameter * second
        + parameter * parameter * parameter
}

fn evaluate_bezier_slope(parameter: f32, first: f32, second: f32) -> f32 {
    let inverse = 1. - parameter;
    3. * inverse * inverse * first
        + 6. * inverse * parameter * (second - first)
        + 3. * parameter * parameter * (1. - second)
}

pub fn ease_in_out(progress: f32) -> f32 {
    const X1: f32 = 0.42;
    const X2: f32 = 0.58;
    let x = progress.clamp(0., 1.);
    let mut parameter = x;
    for _ in 0..8 {
        parameter -=
            (evaluate_bezier(parameter, X1, X2) - x) / evaluate_bezier_slope(parameter, X1, X2);
    }
    evaluate_bezier(parameter.clamp(0., 1.), 0., 1.)
}

pub(crate) fn cubic_bezier(progress: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let x = progress.clamp(0., 1.);
    let (mut low, mut high) = (0_f32, 1_f32);
    for _ in 0..24 {
        let middle = (low + high) / 2.;
        if evaluate_bezier(middle, x1, x2) < x {
            low = middle;
        } else {
            high = middle;
        }
    }
    evaluate_bezier((low + high) / 2., y1, y2)
}

pub fn ease_drawer(progress: f32) -> f32 {
    cubic_bezier(progress, 0.32, 0.72, 0., 1.)
}

pub fn ease_out(progress: f32) -> f32 {
    cubic_bezier(progress, 0., 0., 0.2, 1.)
}

pub fn ease_emphasized(progress: f32) -> f32 {
    cubic_bezier(progress, 0.22, 1., 0.36, 1.)
}

pub fn ease_standard(progress: f32) -> f32 {
    cubic_bezier(progress, 0.4, 0., 0.2, 1.)
}

pub fn ease_accelerate(progress: f32) -> f32 {
    cubic_bezier(progress, 0.3, 0., 0.8, 0.15)
}

#[cfg(test)]
mod tests {
    use super::{ease_accelerate, ease_drawer, ease_in_out, ease_standard};

    #[test]
    fn the_drawer_curves_follow_their_css_cubic_beziers() {
        assert!(ease_drawer(0.).abs() < 0.001);
        assert!((ease_drawer(1.) - 1.).abs() < 0.001);
        assert!((ease_drawer(0.2) - 0.656).abs() < 0.01);
        assert!((ease_standard(0.5) - 0.776).abs() < 0.01);
        assert!(ease_standard(0.).abs() < 0.001);
        assert!((ease_standard(1.) - 1.).abs() < 0.001);
    }

    #[test]
    fn the_accelerate_curve_starts_slow_and_ends_fast() {
        assert!(ease_accelerate(0.).abs() < 0.001);
        assert!((ease_accelerate(1.) - 1.).abs() < 0.001);
        assert!((ease_accelerate(0.5) - 0.154).abs() < 0.01);
        let late_step = ease_accelerate(0.9) - ease_accelerate(0.8);
        assert!(late_step > ease_accelerate(0.2) - ease_accelerate(0.1));
    }

    #[test]
    fn the_easing_follows_the_css_ease_in_out_curve() {
        assert!((ease_in_out(0.5) - 0.5).abs() < 0.001);
        assert!((ease_in_out(0.25) - 0.129).abs() < 0.01);
        assert_eq!(ease_in_out(0.), 0.);
        assert!((ease_in_out(1.) - 1.).abs() < 0.001);
    }
}
