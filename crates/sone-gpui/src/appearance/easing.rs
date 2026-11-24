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

#[cfg(test)]
mod tests {
    use super::ease_in_out;

    #[test]
    fn the_easing_follows_the_css_ease_in_out_curve() {
        assert!((ease_in_out(0.5) - 0.5).abs() < 0.001);
        assert!((ease_in_out(0.25) - 0.129).abs() < 0.01);
        assert_eq!(ease_in_out(0.), 0.);
        assert!((ease_in_out(1.) - 1.).abs() < 0.001);
    }
}
