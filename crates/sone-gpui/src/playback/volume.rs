use gpui_kit::Context;

use super::Player;

impl Player {
    pub fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        if self.is_bit_perfect {
            return;
        }
        let (volume, pre_mute_volume) = resolve_mute_toggle(self.volume, self.pre_mute_volume);
        self.pre_mute_volume = pre_mute_volume;
        self.set_volume(volume, cx);
    }

    pub fn step_volume(&mut self, step: f32, cx: &mut Context<Self>) {
        if self.is_bit_perfect {
            return;
        }
        let volume = (((self.volume + step) * 100.).round() / 100.).clamp(0., 1.);
        if volume != self.volume {
            self.set_volume(volume, cx);
        }
    }
}

fn resolve_mute_toggle(volume: f32, pre_mute_volume: f32) -> (f32, f32) {
    if volume > 0. {
        (0., volume)
    } else if pre_mute_volume > 0. {
        (pre_mute_volume, pre_mute_volume)
    } else {
        (0.5, pre_mute_volume)
    }
}

#[cfg(test)]
mod tests {
    use super::resolve_mute_toggle;

    #[test]
    fn muting_remembers_the_level_and_unmuting_restores_it() {
        assert_eq!(resolve_mute_toggle(0.7, 0.), (0., 0.7));
        assert_eq!(resolve_mute_toggle(0., 0.7), (0.7, 0.7));
    }

    #[test]
    fn unmuting_without_a_remembered_level_uses_half_volume() {
        assert_eq!(resolve_mute_toggle(0., 0.), (0.5, 0.));
    }
}
