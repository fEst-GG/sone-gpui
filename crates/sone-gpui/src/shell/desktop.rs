use std::time::Instant;

use gpui_kit::*;

use super::Layout;
use crate::animation::{Curve, Motion, Segment};
use crate::appearance::DerivedTheme;
use crate::navigation::{render_sidebar, SidebarParts};
use crate::now_playing::PLAYER_BAR_HEIGHT;
use crate::privileges::{OtherDevice, OTHER_DEVICE_BAR_HEIGHT};
use crate::redraw::render_cached;
use crate::window_layout::{AdaptiveLayout, ClassChange};

const CONTENT_FADE_SEGMENT: Segment = Segment {
    start: 0.3,
    end: 1.,
};
const CONTENT_VEIL_OPACITY: f32 = 0.6;

fn compute_veil_opacity(change: ClassChange, motion: Motion, now: Instant) -> f32 {
    let timing = motion.scene_timing(CONTENT_FADE_SEGMENT, Curve::Decelerate);
    let elapsed = now.saturating_duration_since(change.at);
    CONTENT_VEIL_OPACITY * (1. - timing.progress(elapsed))
}

fn render_content_veil(theme: &DerivedTheme, window: &Window, cx: &App) -> Option<Div> {
    let change = AdaptiveLayout::try_global(cx)?.read(cx).class_change()?;
    if !change.is_animated || change.from.uses_mobile_shell() {
        return None;
    }
    let opacity = compute_veil_opacity(change, Motion::read(cx), cx.background_executor().now());
    if opacity <= 0. {
        return None;
    }
    window.request_animation_frame();
    Some(
        div()
            .debug_selector(|| "content-veil".into())
            .absolute()
            .inset_0()
            .bg(theme.bg_base)
            .opacity(opacity),
    )
}

impl Layout {
    pub(super) fn render_desktop(
        &self,
        header: Div,
        theme: &DerivedTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Div, f32) {
        let sidebar = self.sidebar.read(cx);
        let page_area = match sidebar.is_fullscreen() {
            true => render_cached(sidebar.panel().clone(), window),
            false => render_cached(self.page_area.clone(), window),
        }
        .relative()
        .children(render_content_veil(theme, window, cx));
        let content = div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(page_area.flex_1().min_h_0())
            .into_any_element();
        let has_other_device = OtherDevice::global(cx).read(cx).session().is_some();
        let other_device_bar = has_other_device.then(|| {
            render_cached(self.other_device_bar.clone(), window)
                .w_full()
                .h(px(OTHER_DEVICE_BAR_HEIGHT))
                .flex_shrink_0()
        });
        let player_bar = div()
            .w_full()
            .flex_shrink_0()
            .child(
                render_cached(self.player_bar.clone(), window)
                    .w_full()
                    .h(px(PLAYER_BAR_HEIGHT)),
            )
            .children(other_device_bar);
        let bars_height = PLAYER_BAR_HEIGHT + f32::from(has_other_device) * OTHER_DEVICE_BAR_HEIGHT;
        let layout = render_layout(
            theme,
            render_sidebar(&self.sidebar, window, cx),
            content,
            player_bar,
        );
        (layout, bars_height)
    }
}

pub fn render_layout(
    theme: &DerivedTheme,
    sidebar: SidebarParts,
    content: AnyElement,
    player_bar: impl IntoElement,
) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.bg_overlay)
        .text_color(theme.text_primary)
        .overflow_hidden()
        .child(
            div()
                .relative()
                .flex()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .child(sidebar.slot)
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .bg(theme.bg_base)
                        .child(content),
                )
                .children(
                    sidebar
                        .overlay
                        .map(|overlay| overlay.absolute().top_0().left_0()),
                ),
        )
        .child(player_bar)
}
