use std::time::Duration;

use gpui_kit::base::slider::{SliderEvent, SliderState};
use gpui_kit::base::{Slider, SliderIndicator, SliderTrack};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::DerivedTheme;
use crate::pages::measure::MeasuredBounds;
use crate::playback::Player;
use crate::popup_menu::render_menu_panel;

const WHEEL_STEP: f32 = 0.05;
const KNOB_SIZE: f32 = 10.;
const LOCKED_OPACITY: f32 = 0.4;
const POPOVER_BAR_WIDTH: f32 = 120.;
const POPOVER_PADDING: f32 = 12.;
const COMPACT_ICON_SIZE: f32 = 28.;
const POPOVER_CLOSE_DELAY: Duration = Duration::from_millis(300);

pub struct VolumeSlider {
    player: Entity<Player>,
    width: f32,
    bounds: MeasuredBounds,
    is_dragging: bool,
    is_compact: bool,
    is_icon_hovered: bool,
    is_popover_hovered: bool,
    is_popover_open: bool,
    close_task: Option<Task<()>>,
    slider: Entity<SliderState>,
    _slider_subscription: Subscription,
    _player_observation: Subscription,
}

impl VolumeSlider {
    pub fn new(player: Entity<Player>, width: f32, cx: &mut Context<Self>) -> Self {
        Self::build(player, width, false, cx)
    }

    pub fn new_compact(player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        Self::build(player, POPOVER_BAR_WIDTH, true, cx)
    }

    fn build(player: Entity<Player>, width: f32, is_compact: bool, cx: &mut Context<Self>) -> Self {
        let slider = cx.new(|_| SliderState::new().min(0.).max(1.).step(0.01));
        let slider_subscription = cx.subscribe(&slider, |this, _, event: &SliderEvent, cx| {
            let (SliderEvent::Change(value) | SliderEvent::Release(value)) = event;
            this.is_dragging = matches!(event, SliderEvent::Change(_)) && !this.is_locked(cx);
            this.set_volume(value.end(), cx);
            this.sync_popover(cx);
            cx.notify();
        });
        let player_observation = cx.observe(&player, |_, _, cx| cx.notify());
        Self {
            player,
            width,
            bounds: MeasuredBounds::default(),
            is_dragging: false,
            is_compact,
            is_icon_hovered: false,
            is_popover_hovered: false,
            is_popover_open: false,
            close_task: None,
            slider,
            _slider_subscription: slider_subscription,
            _player_observation: player_observation,
        }
    }

    fn sync_popover(&mut self, cx: &mut Context<Self>) {
        if self.is_icon_hovered || self.is_popover_hovered || self.is_dragging {
            self.is_popover_open = true;
            self.close_task = None;
            return;
        }
        if !self.is_popover_open || self.close_task.is_some() {
            return;
        }
        self.close_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(POPOVER_CLOSE_DELAY).await;
            this.update(cx, |this, cx| {
                this.close_task = None;
                if !(this.is_icon_hovered || this.is_popover_hovered || this.is_dragging) {
                    this.is_popover_open = false;
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    pub fn is_dragging(&self) -> bool {
        self.is_dragging
    }

    #[cfg(test)]
    pub fn slider_value(&self, cx: &App) -> f32 {
        self.slider.read(cx).value().end()
    }

    fn volume(&self, cx: &App) -> f32 {
        self.player.read(cx).volume()
    }

    fn is_locked(&self, cx: &App) -> bool {
        self.player.read(cx).is_bit_perfect()
    }

    fn displayed_volume(&self, cx: &App) -> f32 {
        if self.is_locked(cx) {
            return 1.;
        }
        self.volume(cx)
    }

    fn set_volume(&mut self, volume: f32, cx: &mut Context<Self>) {
        let volume = volume.clamp(0., 1.);
        if self.is_locked(cx) || volume == self.volume(cx) {
            return;
        }
        self.player
            .update(cx, |player, cx| player.set_volume(volume, cx));
    }

    fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        self.player.update(cx, |player, cx| player.toggle_mute(cx));
    }

    fn step_by_wheel(&mut self, event: &ScrollEvent, window: &Window, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(window.line_height()).y;
        if delta == px(0.) {
            return;
        }
        let step = if delta > px(0.) {
            WHEEL_STEP
        } else {
            -WHEEL_STEP
        };
        let volume = self.volume(cx);
        self.set_volume(((volume + step) * 100.).round() / 100., cx);
    }

    fn render_bar(
        &self,
        volume: f32,
        is_active: bool,
        cursor: CursorStyle,
        theme: &DerivedTheme,
    ) -> impl IntoElement {
        let fill = relative(volume);
        let bar_height = if is_active { 4. } else { 3. };
        Slider::new(&self.slider).flex_1().cursor(cursor).child(
            SliderTrack::new(&self.slider)
                .w_full()
                .h(px(12.))
                .flex()
                .items_center()
                .child(
                    SliderIndicator::new(&self.slider)
                        .debug_selector(|| "volume-bar".into())
                        .relative()
                        .w_full()
                        .h(px(bar_height))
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
                                .bg(if is_active {
                                    theme.accent
                                } else {
                                    theme.slider_fill
                                }),
                        )
                        .when(is_active, |this| {
                            this.child(
                                div()
                                    .debug_selector(|| "volume-knob".into())
                                    .absolute()
                                    .top(px((bar_height - KNOB_SIZE) / 2.))
                                    .left(fill)
                                    .ml(px(-KNOB_SIZE / 2.))
                                    .size(px(KNOB_SIZE))
                                    .rounded_full()
                                    .bg(theme.text_primary)
                                    .shadow_sm(),
                            )
                        }),
                ),
        )
    }

    fn render_mute_button(
        &self,
        icon: &'static str,
        is_locked: bool,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let hit_size = self.is_compact.then_some(COMPACT_ICON_SIZE);
        let hover_text = theme.text_primary;
        let icon_color = if is_locked {
            theme.text_faint
        } else {
            theme.text_secondary
        };
        let cursor = if is_locked {
            CursorStyle::OperationNotAllowed
        } else {
            CursorStyle::PointingHand
        };
        div()
            .id("volume-mute")
            .debug_selector(|| "volume-mute".into())
            .flex_shrink_0()
            .when_some(hit_size, |this, size| {
                this.size(px(size)).flex().items_center().justify_center()
            })
            .cursor(cursor)
            .text_color(icon_color)
            .when(!is_locked, |this| {
                this.hover(move |style| style.text_color(hover_text))
            })
            .child(svg().path(icon).size(px(16.)).text_color(icon_color))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_mute(cx)))
    }

    fn render_compact(
        &mut self,
        icon: &'static str,
        volume: f32,
        is_locked: bool,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_popover_open = !is_locked && self.is_popover_open;
        let cursor = if is_locked {
            CursorStyle::OperationNotAllowed
        } else {
            CursorStyle::PointingHand
        };
        div()
            .id("volume-slider")
            .relative()
            .flex_shrink_0()
            .when(is_locked, |this| this.opacity(LOCKED_OPACITY))
            .child(
                self.render_mute_button(icon, is_locked, theme, cx)
                    .on_hover(cx.listener(|this, is_hovered: &bool, _, cx| {
                        this.is_icon_hovered = *is_hovered;
                        this.sync_popover(cx);
                        cx.notify();
                    }))
                    .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                        this.step_by_wheel(event, window, cx);
                    })),
            )
            .when(is_popover_open, |this| {
                let panel = render_menu_panel(theme)
                    .id("volume-popover")
                    .w(px(POPOVER_BAR_WIDTH + 2. * POPOVER_PADDING))
                    .p(px(POPOVER_PADDING))
                    .on_hover(cx.listener(|this, is_hovered: &bool, _, cx| {
                        this.is_popover_hovered = *is_hovered;
                        this.sync_popover(cx);
                        cx.notify();
                    }))
                    .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                        this.step_by_wheel(event, window, cx);
                    }))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .child(self.render_bar(volume, true, cursor, theme)),
                    );
                this.child(
                    deferred(div().absolute().bottom_full().right_0().child(panel))
                        .with_priority(1),
                )
            })
    }
}

impl Render for VolumeSlider {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let volume = self.displayed_volume(cx);
        let is_locked = self.is_locked(cx);
        if self.slider.read(cx).value().end() != volume {
            self.slider
                .update(cx, |slider, cx| slider.set_value(volume, window, cx));
        }
        let icon = if volume == 0. {
            "icons/volume-x.svg"
        } else if volume < 0.5 {
            "icons/volume-1.svg"
        } else {
            "icons/volume-2.svg"
        };
        if self.is_compact {
            return self
                .render_compact(icon, volume, is_locked, &theme, cx)
                .into_any_element();
        }
        let is_active = self.is_dragging || self.bounds.contains(&window.mouse_position());
        let cursor = if is_locked {
            CursorStyle::OperationNotAllowed
        } else {
            CursorStyle::PointingHand
        };
        div()
            .id("volume-slider")
            .w(px(self.width))
            .on_hover(cx.listener(|_, _: &bool, _, cx| cx.notify()))
            .child(self.bounds.probe())
            .flex()
            .items_center()
            .gap_2()
            .when(is_locked, |this| this.opacity(LOCKED_OPACITY))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                this.step_by_wheel(event, window, cx);
            }))
            .child(self.render_mute_button(icon, is_locked, &theme, cx))
            .child(self.render_bar(volume, is_active, cursor, &theme))
            .into_any_element()
    }
}
