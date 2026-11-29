use gpui_kit::*;

use super::Sidebar;
use crate::animation::{Curve, Motion, Segment};
use crate::window_layout::HeightChange;

const CRAMPED_SEGMENT: Segment = Segment {
    start: 0.,
    end: 0.5,
};
const CRAMPED_VEIL_OPACITY: f32 = 0.4;

impl Sidebar {
    pub(super) fn veil_cramped_panel(
        &mut self,
        change: Option<HeightChange>,
        cx: &mut Context<Self>,
    ) {
        let motion = Motion::read(cx);
        let now = cx.background_executor().now();
        if change.is_none() || motion.duration().is_zero() || self.is_veiling(now) {
            return;
        }
        self.is_overlaid = true;
        self.panel_veil.jump_to(CRAMPED_VEIL_OPACITY, now);
        let timing = motion.scene_timing(CRAMPED_SEGMENT, Curve::Decelerate);
        self.panel_veil.retarget_with(0., timing, now);
    }
}
