use gpui_kit::base::slider::SliderState;
use gpui_kit::base::{Slider, SliderIndicator, SliderTrack};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::{is_ring_visible, render_focus_ring, use_focus_handle};
use crate::appearance::{DerivedTheme, TypeRole};

const TRACK_WIDTH: f32 = 160.;
const BAR_HEIGHT: f32 = 4.;
const KNOB_SIZE: f32 = 12.;
const VALUE_WIDTH: f32 = 52.;

#[derive(IntoElement)]
pub struct SettingSlider {
    id: &'static str,
    state: Entity<SliderState>,
    label: SharedString,
    value_text: SharedString,
}

impl SettingSlider {
    pub fn new(
        id: &'static str,
        state: &Entity<SliderState>,
        label: impl Into<SharedString>,
        value_text: impl Into<SharedString>,
    ) -> Self {
        Self {
            id,
            state: state.clone(),
            label: label.into(),
            value_text: value_text.into(),
        }
    }
}

impl RenderOnce for SettingSlider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let id = self.id;
        let focus_handle = use_focus_handle(id, "focus", window, cx);
        let state = self.state.read(cx);
        let range = state.max_value() - state.min_value();
        let fraction = (state.value().end() - state.min_value()) / range;
        let fill = relative(fraction.clamp(0., 1.));
        let is_ringed = is_ring_visible(&focus_handle, window);
        let bar = SliderIndicator::new(&self.state)
            .debug_selector(move || format!("{id}-bar"))
            .relative()
            .w_full()
            .h(px(BAR_HEIGHT))
            .rounded_full()
            .bg(theme.slider_track)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .h_full()
                    .w(fill)
                    .rounded_full()
                    .bg(theme.accent),
            )
            .child(
                div()
                    .debug_selector(move || format!("{id}-knob"))
                    .absolute()
                    .top(px((BAR_HEIGHT - KNOB_SIZE) / 2.))
                    .left(fill)
                    .ml(px(-KNOB_SIZE / 2.))
                    .size(px(KNOB_SIZE))
                    .rounded_full()
                    .bg(theme.text_primary)
                    .shadow_sm(),
            );
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .flex_shrink_0()
            .child(
                div()
                    .relative()
                    .w(px(TRACK_WIDTH))
                    .child(
                        Slider::new(&self.state)
                            .track_focus(&focus_handle)
                            .accessibility_label(self.label)
                            .w_full()
                            .cursor_pointer()
                            .child(
                                SliderTrack::new(&self.state)
                                    .w_full()
                                    .h(px(16.))
                                    .flex()
                                    .items_center()
                                    .child(bar),
                            ),
                    )
                    .when(is_ringed, |this| {
                        this.child(render_focus_ring(-3., 6., &theme))
                    }),
            )
            .child(
                div()
                    .debug_selector(move || format!("{id}-value"))
                    .w(px(VALUE_WIDTH))
                    .text_size(px(12.))
                    .font_weight(TypeRole::LabelMedium.weight())
                    .text_color(theme.text_muted)
                    .child(self.value_text),
            )
    }
}
