use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::Layout;
use crate::animation::{Curve, Segment};
use crate::appearance::DerivedTheme;
use crate::header::SearchBar;
use crate::navigation::{render_leaving_sidebar, AppView};
use crate::now_playing::PLAYER_BAR_HEIGHT;
use crate::privileges::{OtherDevice, OTHER_DEVICE_BAR_HEIGHT};
use crate::redraw::render_cached;
use crate::window_layout::{ClassScene, Shell};

pub(super) const BAR_ENTER_SEGMENT: Segment = Segment {
    start: 0.3,
    end: 0.85,
};
pub(super) const LEAVE_SEGMENT: Segment = Segment {
    start: 0.,
    end: 0.35,
};
const ACTIONS_SEGMENT: Segment = Segment {
    start: 0.2,
    end: 0.6,
};
const TINY_ENTER_SEGMENT: Segment = Segment {
    start: 0.2,
    end: 1.,
};
const TINY_LEAVE_SEGMENT: Segment = Segment {
    start: 0.,
    end: 0.3,
};
const CONTENT_VEIL_OPACITY: f32 = 0.6;
const LEAVING_SEARCH_WIDTH: f32 = 256.;

pub(super) fn render_content_veil(scene: Option<&ClassScene>, theme: &DerivedTheme) -> Option<Div> {
    let veil = scene?.veil_fraction();
    (veil > 0.).then(|| {
        div()
            .debug_selector(|| "content-veil".into())
            .absolute()
            .inset_0()
            .bg(theme.bg_base)
            .opacity(CONTENT_VEIL_OPACITY * veil)
    })
}

pub(super) fn render_inert_cover() -> Div {
    div().absolute().inset_0().occlude()
}

pub(super) fn render_tiny_entry(scene: Option<&ClassScene>, view: impl IntoElement) -> Div {
    let progress = scene
        .filter(|scene| scene.previous_shell() != Shell::Tiny)
        .map(|scene| scene.compute_enter_progress(TINY_ENTER_SEGMENT, Curve::Decelerate));
    div()
        .size_full()
        .when_some(progress, |this, progress| this.opacity(progress))
        .child(view)
}

pub(super) fn enter_from_below(
    scene: Option<&ClassScene>,
    segment: Segment,
    distance: f32,
    child: impl IntoElement,
) -> Div {
    let progress = scene
        .filter(|scene| scene.previous_shell() != scene.shell())
        .map(|scene| scene.compute_enter_progress(segment, Curve::Emphasized));
    div()
        .w_full()
        .flex_shrink_0()
        .when_some(progress, |this, progress| {
            this.relative()
                .top(px((1. - progress) * distance))
                .opacity(progress)
        })
        .child(child)
}

impl Layout {
    pub(super) fn render_header_actions(
        &self,
        scene: Option<&ClassScene>,
        search_bar: &Entity<SearchBar>,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_mobile = scene.map_or_else(
            || crate::window_layout::AdaptiveLayout::uses_mobile_shell(cx),
            |scene| scene.shell() == Shell::Mobile,
        );
        let current = match is_mobile {
            true => self.render_mobile_actions(theme, cx),
            false => search_bar.clone().into_any_element(),
        };
        let Some(scene) = scene.filter(|scene| scene.is_between(Shell::Desktop, Shell::Mobile))
        else {
            return current;
        };
        let leaving = match is_mobile {
            true => (!matches!(self.history.current(), AppView::Search { .. })).then(|| {
                div()
                    .w(px(LEAVING_SEARCH_WIDTH))
                    .child(search_bar.clone())
                    .into_any_element()
            }),
            false => Some(self.render_mobile_actions(theme, cx)),
        };
        div()
            .relative()
            .child(
                div()
                    .opacity(scene.compute_enter_progress(ACTIONS_SEGMENT, Curve::Decelerate))
                    .child(current),
            )
            .children(leaving.map(|leaving| {
                div()
                    .debug_selector(|| "header-actions-leaving".into())
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right_0()
                    .flex()
                    .items_center()
                    .opacity(scene.compute_leave_progress(ACTIONS_SEGMENT))
                    .child(leaving)
                    .child(render_inert_cover())
            }))
            .into_any_element()
    }

    pub(super) fn render_leaving_chrome(
        &mut self,
        scene: &ClassScene,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        match (scene.previous_shell(), scene.shell()) {
            (Shell::Desktop, Shell::Mobile) => {
                let has_other_device = OtherDevice::global(cx).read(cx).session().is_some();
                let bottom_inset =
                    PLAYER_BAR_HEIGHT + f32::from(has_other_device) * OTHER_DEVICE_BAR_HEIGHT;
                let sidebar = render_leaving_sidebar(
                    &self.sidebar,
                    scene.compute_leave_progress(LEAVE_SEGMENT),
                    bottom_inset,
                    window,
                    cx,
                );
                [sidebar, self.render_leaving_player_bar(scene, window)]
                    .into_iter()
                    .flatten()
                    .map(IntoElement::into_any_element)
                    .collect()
            }
            (Shell::Mobile, Shell::Desktop) => self.render_leaving_mobile_chrome(scene, window, cx),
            (Shell::Tiny, _) => self
                .render_leaving_tiny(scene)
                .into_iter()
                .map(IntoElement::into_any_element)
                .collect(),
            _ => Vec::new(),
        }
    }

    fn render_leaving_player_bar(&self, scene: &ClassScene, window: &Window) -> Option<Div> {
        let progress = scene.compute_leave_progress(LEAVE_SEGMENT);
        (progress > 0.).then(|| {
            div()
                .debug_selector(|| "player-bar-leaving".into())
                .absolute()
                .left_0()
                .bottom(px(-(1. - progress) * PLAYER_BAR_HEIGHT))
                .w(scene.previous_viewport().width)
                .h(px(PLAYER_BAR_HEIGHT))
                .opacity(progress)
                .child(render_cached(self.player_bar.clone(), window).size_full())
                .child(render_inert_cover())
        })
    }

    fn render_leaving_tiny(&self, scene: &ClassScene) -> Option<Div> {
        let progress = scene.compute_leave_progress(TINY_LEAVE_SEGMENT);
        let view = self.tiny_view.clone()?;
        (progress > 0. && scene.fits_viewport()).then(|| {
            div()
                .debug_selector(|| "tiny-leaving".into())
                .absolute()
                .top_0()
                .left_0()
                .w(scene.previous_viewport().width)
                .h(scene.previous_viewport().height)
                .opacity(progress)
                .child(view)
                .child(render_inert_cover())
        })
    }
}
