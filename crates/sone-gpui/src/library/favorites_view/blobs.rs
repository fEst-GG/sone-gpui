pub struct Blob {
    pub color: u32,
    pub size: [f32; 2],
    pub origin: [f32; 2],
    drift: Track<2>,
    scale: Track<1>,
    opacity: Track<1>,
}

struct Track<const N: usize> {
    period_secs: f32,
    delay_secs: f32,
    stops: &'static [(f32, [f32; N])],
}

pub struct BlobState {
    pub offset: [f32; 2],
    pub scale: f32,
    pub opacity: f32,
}

pub const BLOBS: [Blob; 3] = [
    Blob {
        color: 0x450af5,
        size: [0.7975, 2.325],
        origin: [-0.1738, -0.7125],
        drift: Track {
            period_secs: 23.,
            delay_secs: 4.,
            stops: &[
                (0., [0., 0.]),
                (0.28, [0.152, 0.061]),
                (0.52, [0.043, -0.074]),
                (0.76, [-0.096, 0.038]),
                (1., [0., 0.]),
            ],
        },
        scale: Track {
            period_secs: 19.,
            delay_secs: 7.,
            stops: &[(0., [1.]), (0.37, [1.14]), (0.68, [0.94]), (1., [1.])],
        },
        opacity: Track {
            period_secs: 31.,
            delay_secs: 11.,
            stops: &[(0., [0.85]), (0.46, [0.58]), (1., [0.85])],
        },
    },
    Blob {
        color: 0x8e2de2,
        size: [0.725, 2.17],
        origin: [0.1375, -0.485],
        drift: Track {
            period_secs: 29.,
            delay_secs: 9.,
            stops: &[
                (0., [0., 0.]),
                (0.31, [-0.174, 0.079]),
                (0.58, [-0.061, -0.052]),
                (0.81, [0.098, 0.044]),
                (1., [0., 0.]),
            ],
        },
        scale: Track {
            period_secs: 17.,
            delay_secs: 2.,
            stops: &[(0., [1.]), (0.44, [1.19]), (0.79, [0.96]), (1., [1.])],
        },
        opacity: Track {
            period_secs: 37.,
            delay_secs: 19.,
            stops: &[(0., [0.85]), (0.53, [0.6]), (1., [0.85])],
        },
    },
    Blob {
        color: 0x00d2ff,
        size: [0.6525, 2.015],
        origin: [0.3988, -0.5575],
        drift: Track {
            period_secs: 26.,
            delay_secs: 15.,
            stops: &[
                (0., [0., 0.]),
                (0.24, [-0.127, -0.081]),
                (0.49, [0.064, 0.056]),
                (0.73, [0.131, -0.033]),
                (1., [0., 0.]),
            ],
        },
        scale: Track {
            period_secs: 21.,
            delay_secs: 5.,
            stops: &[(0., [1.]), (0.41, [1.11]), (0.72, [0.9]), (1., [1.])],
        },
        opacity: Track {
            period_secs: 41.,
            delay_secs: 6.,
            stops: &[(0., [0.6]), (0.48, [0.38]), (1., [0.6])],
        },
    },
];

fn bezier(parameter: f32, first: f32, second: f32) -> f32 {
    let inverse = 1. - parameter;
    3. * inverse * inverse * parameter * first
        + 3. * inverse * parameter * parameter * second
        + parameter * parameter * parameter
}

fn bezier_slope(parameter: f32, first: f32, second: f32) -> f32 {
    let inverse = 1. - parameter;
    3. * inverse * inverse * first
        + 6. * inverse * parameter * (second - first)
        + 3. * parameter * parameter * (1. - second)
}

fn ease_in_out(progress: f32) -> f32 {
    const X1: f32 = 0.42;
    const X2: f32 = 0.58;
    let x = progress.clamp(0., 1.);
    let mut parameter = x;
    for _ in 0..8 {
        parameter -= (bezier(parameter, X1, X2) - x) / bezier_slope(parameter, X1, X2);
    }
    bezier(parameter.clamp(0., 1.), 0., 1.)
}

impl<const N: usize> Track<N> {
    fn sample(&self, time_secs: f32) -> [f32; N] {
        let phase = (time_secs + self.delay_secs).rem_euclid(self.period_secs) / self.period_secs;
        let next = self
            .stops
            .iter()
            .position(|(offset, _)| *offset >= phase)
            .unwrap_or(self.stops.len() - 1)
            .max(1);
        let (start, from) = self.stops[next - 1];
        let (end, to) = self.stops[next];
        let progress = ease_in_out((phase - start) / (end - start));
        std::array::from_fn(|axis| from[axis] + (to[axis] - from[axis]) * progress)
    }
}

impl Blob {
    pub fn state_at(&self, time_secs: f32) -> BlobState {
        BlobState {
            offset: self.drift.sample(time_secs),
            scale: self.scale.sample(time_secs)[0],
            opacity: self.opacity.sample(time_secs)[0],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::BLOBS;

    #[test]
    fn a_blob_rests_at_the_start_of_its_period() {
        let blob = &BLOBS[0];
        let drift_start = blob.drift.period_secs - blob.drift.delay_secs;
        assert_eq!(blob.drift.sample(drift_start), [0., 0.]);
        let quarter = drift_start + 0.28 * blob.drift.period_secs;
        let [x, y] = blob.drift.sample(quarter);
        assert!((x - 0.152).abs() < 0.001 && (y - 0.061).abs() < 0.001);
    }

    #[test]
    fn the_easing_follows_the_css_ease_in_out_curve() {
        assert!((super::ease_in_out(0.5) - 0.5).abs() < 0.001);
        assert!((super::ease_in_out(0.25) - 0.129).abs() < 0.01);
        assert_eq!(super::ease_in_out(0.), 0.);
        assert!((super::ease_in_out(1.) - 1.).abs() < 0.001);
    }

    #[test]
    fn every_value_stays_between_its_stops() {
        for blob in &BLOBS {
            for tick in 0..600 {
                let state = blob.state_at(tick as f32 / 5.);
                assert!((0.38..=0.85).contains(&state.opacity));
                assert!((0.9..=1.19).contains(&state.scale));
                assert!(state.offset.iter().all(|axis| axis.abs() <= 0.175));
            }
        }
    }
}
