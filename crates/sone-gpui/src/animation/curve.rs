use tidal_client::settings::MotionCharacter;

use crate::appearance::{
    cubic_bezier, ease_accelerate, ease_drawer, ease_emphasized, ease_in_out, ease_out,
    ease_standard,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    Standard,
    Emphasized,
    Decelerate,
    Accelerate,
    InOut,
    Drawer,
    Popup,
    Scroll,
    Linear,
}

impl Curve {
    pub fn ease(self, character: MotionCharacter) -> fn(f32) -> f32 {
        match (character, self) {
            (_, Self::Linear) => ease_linear,
            (MotionCharacter::Springy, Self::Emphasized | Self::Drawer | Self::Popup) => {
                ease_spring
            }
            (MotionCharacter::Snappy, _) => self.snappy_ease(),
            (MotionCharacter::Calm | MotionCharacter::Springy, _) => self.calm_ease(),
        }
    }

    pub fn exit_ease(self, character: MotionCharacter) -> fn(f32) -> f32 {
        match character {
            MotionCharacter::Springy => self.calm_ease(),
            MotionCharacter::Calm | MotionCharacter::Snappy => self.ease(character),
        }
    }

    fn calm_ease(self) -> fn(f32) -> f32 {
        match self {
            Self::Standard => ease_standard,
            Self::Emphasized => ease_emphasized,
            Self::Decelerate => ease_out,
            Self::Accelerate => ease_accelerate,
            Self::InOut => ease_in_out,
            Self::Drawer => ease_drawer,
            Self::Popup => ease_out_quint,
            Self::Scroll => ease_out_cubic,
            Self::Linear => ease_linear,
        }
    }

    fn snappy_ease(self) -> fn(f32) -> f32 {
        match self {
            Self::Standard => |progress| cubic_bezier(progress, 0.2, 0., 0., 1.),
            Self::Emphasized => |progress| cubic_bezier(progress, 0.05, 0.9, 0.05, 1.),
            Self::Decelerate => |progress| cubic_bezier(progress, 0., 0., 0., 1.),
            Self::Accelerate => |progress| cubic_bezier(progress, 0.4, 0., 1., 1.),
            Self::InOut => |progress| cubic_bezier(progress, 0.65, 0., 0.35, 1.),
            Self::Drawer => |progress| cubic_bezier(progress, 0.2, 0.9, 0., 1.),
            Self::Popup => |progress| cubic_bezier(progress, 0.16, 1., 0.3, 1.),
            Self::Scroll => |progress| cubic_bezier(progress, 0.1, 0.9, 0.2, 1.),
            Self::Linear => ease_linear,
        }
    }
}

fn ease_linear(progress: f32) -> f32 {
    progress.clamp(0., 1.)
}

fn ease_out_cubic(progress: f32) -> f32 {
    1. - (1. - progress.clamp(0., 1.)).powi(3)
}

fn ease_out_quint(progress: f32) -> f32 {
    1. - (1. - progress.clamp(0., 1.)).powi(5)
}

fn ease_spring(progress: f32) -> f32 {
    cubic_bezier(progress, 0.3, 1.2, 0.6, 1.)
}
