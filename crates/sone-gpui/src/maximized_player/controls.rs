use std::time::Duration;

use gpui_kit::{Pixels, Point};

pub const HIDE_DELAY: Duration = Duration::from_secs(3);

#[derive(Debug)]
pub struct ControlsVisibility {
    is_visible: bool,
    last_pointer: Option<Point<Pixels>>,
}

impl ControlsVisibility {
    pub fn new() -> Self {
        Self {
            is_visible: true,
            last_pointer: None,
        }
    }

    pub fn is_visible(&self) -> bool {
        self.is_visible
    }

    pub fn wake(&mut self, pointer: Option<Point<Pixels>>) -> bool {
        if let Some(pointer) = pointer {
            if self.last_pointer == Some(pointer) {
                return false;
            }
            self.last_pointer = Some(pointer);
        }
        self.is_visible = true;
        true
    }

    pub fn expire(&mut self, is_dragging: bool) {
        if !is_dragging {
            self.is_visible = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{point, px};

    use super::ControlsVisibility;

    #[test]
    fn the_controls_hide_on_expiry_and_a_pointer_move_brings_them_back() {
        let mut controls = ControlsVisibility::new();
        assert!(controls.is_visible());
        controls.expire(false);
        assert!(!controls.is_visible());
        assert!(controls.wake(Some(point(px(5.), px(5.)))));
        assert!(controls.is_visible());
    }

    #[test]
    fn a_drag_in_progress_keeps_the_controls_up() {
        let mut controls = ControlsVisibility::new();
        controls.expire(true);
        assert!(controls.is_visible());
    }

    #[test]
    fn a_move_to_the_same_position_does_not_wake_the_controls() {
        let mut controls = ControlsVisibility::new();
        assert!(controls.wake(Some(point(px(5.), px(5.)))));
        controls.expire(false);
        assert!(!controls.wake(Some(point(px(5.), px(5.)))));
        assert!(!controls.is_visible());
        assert!(controls.wake(None));
        assert!(controls.is_visible());
    }
}
