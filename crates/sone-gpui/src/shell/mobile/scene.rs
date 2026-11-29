use gpui_kit::*;

use super::mini_bar::MINI_BAR_HEIGHT;
use super::tab_bar::{NavigationTab, TabBar, TAB_BAR_HEIGHT};
use crate::animation::Segment;
use crate::now_playing::Drawer;
use crate::privileges::{OtherDevice, OTHER_DEVICE_BAR_HEIGHT};
use crate::redraw::render_cached;
use crate::shell::class_scene::{render_inert_cover, LEAVE_SEGMENT};
use crate::shell::Layout;
use crate::window_layout::ClassScene;

pub(in crate::shell) const TAB_BAR_ENTER_SEGMENT: Segment = Segment {
    start: 0.25,
    end: 0.75,
};
pub(in crate::shell) const MINI_BAR_ENTER_SEGMENT: Segment = Segment {
    start: 0.35,
    end: 0.85,
};
pub(in crate::shell) const MINI_BAR_SLIDE: f32 = 12.;
const MINI_BAR_LEAVE_SEGMENT: Segment = Segment {
    start: 0.,
    end: 0.3,
};

impl Layout {
    pub(in crate::shell) fn render_leaving_mobile_chrome(
        &self,
        scene: &ClassScene,
        window: &Window,
        cx: &App,
    ) -> Vec<AnyElement> {
        let width = scene.previous_viewport().width;
        let tab_progress = scene.compute_leave_progress(LEAVE_SEGMENT);
        let active_tab = NavigationTab::for_history(self.history.visited_views());
        let tab_bar = (tab_progress > 0.).then(|| {
            div()
                .debug_selector(|| "tab-bar-leaving".into())
                .absolute()
                .left_0()
                .bottom(px(-(1. - tab_progress) * TAB_BAR_HEIGHT))
                .w(width)
                .opacity(tab_progress)
                .child(TabBar::new(active_tab))
                .into_any_element()
        });
        let mini_progress = scene.compute_leave_progress(MINI_BAR_LEAVE_SEGMENT);
        let has_mini_bar = self.mobile.has_track && !Drawer::global(cx).read(cx).is_open();
        let has_other_device = OtherDevice::global(cx).read(cx).session().is_some();
        let mini_bar = (has_mini_bar && mini_progress > 0.).then(|| {
            div()
                .debug_selector(|| "mini-bar-leaving".into())
                .absolute()
                .left_0()
                .bottom(px(
                    TAB_BAR_HEIGHT + f32::from(has_other_device) * OTHER_DEVICE_BAR_HEIGHT
                ))
                .w(width)
                .h(px(MINI_BAR_HEIGHT))
                .opacity(mini_progress)
                .child(render_cached(self.mobile.mini_bar.clone(), window).size_full())
                .child(render_inert_cover())
                .into_any_element()
        });
        [tab_bar, mini_bar].into_iter().flatten().collect()
    }
}
