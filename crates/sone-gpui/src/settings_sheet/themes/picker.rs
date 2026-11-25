use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::*;

use super::hsv::Hsv;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::pages::measure::MeasuredBounds;
use crate::signal_path::MONO;

const WIDTH: f32 = 230.;
const AREA_HEIGHT: f32 = 120.;
const BAR_HEIGHT: f32 = 13.;
const KNOB_SIZE: f32 = 13.;
const HUE_STOPS: [u32; 7] = [
    0xff0000, 0xffff00, 0x00ff00, 0x00ffff, 0x0000ff, 0xff00ff, 0xff0000,
];

pub struct ColorPicked(pub String);

#[derive(Clone, Copy)]
enum PickerDrag {
    Area,
    Bar,
}

struct EmptyDragView;

impl Render for EmptyDragView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

pub struct ColorPicker {
    hsv: Hsv,
    input: Entity<InputState>,
    area_bounds: MeasuredBounds,
    bar_bounds: MeasuredBounds,
    _subscription: Subscription,
}

impl EventEmitter<ColorPicked> for ColorPicker {}

fn is_hex_color(text: &str) -> bool {
    let digits = text.strip_prefix('#').unwrap_or(text);
    digits.len() == 6 && digits.chars().all(|digit| digit.is_ascii_hexdigit())
}

fn compute_fraction(start: Pixels, length: Pixels, position: Pixels) -> f32 {
    (f32::from(position - start) / f32::from(length)).clamp(0., 1.)
}

impl ColorPicker {
    pub fn new(hex: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let value = hex.to_string();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
        let subscription = cx.subscribe(&input, |this, input, event: &InputEvent, cx| {
            if !matches!(event, InputEvent::Change) {
                return;
            }
            let text = input.read(cx).value().trim().to_lowercase();
            if !is_hex_color(&text) {
                return;
            }
            let hex = format!("#{}", text.trim_start_matches('#'));
            if hex == this.hsv.to_hex() {
                return;
            }
            this.hsv = Hsv::from_hex(&hex);
            cx.emit(ColorPicked(hex));
            cx.notify();
        });
        Self {
            hsv: Hsv::from_hex(hex),
            input,
            area_bounds: MeasuredBounds::default(),
            bar_bounds: MeasuredBounds::default(),
            _subscription: subscription,
        }
    }

    pub fn set_color(&mut self, hex: &str, window: &mut Window, cx: &mut Context<Self>) {
        if hex.eq_ignore_ascii_case(&self.hsv.to_hex()) {
            return;
        }
        self.hsv = Hsv::from_hex(hex);
        self.show_hex(window, cx);
        cx.notify();
    }

    fn show_hex(&self, window: &mut Window, cx: &mut Context<Self>) {
        let hex = self.hsv.to_hex();
        self.input
            .update(cx, |input, cx| input.set_value(hex, window, cx));
    }

    fn pick(
        &mut self,
        handle: PickerDrag,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match handle {
            PickerDrag::Area => {
                let bounds = self.area_bounds.get();
                self.hsv.saturation =
                    compute_fraction(bounds.origin.x, bounds.size.width, position.x);
                self.hsv.value =
                    1. - compute_fraction(bounds.origin.y, bounds.size.height, position.y);
            }
            PickerDrag::Bar => {
                let bounds = self.bar_bounds.get();
                self.hsv.hue =
                    compute_fraction(bounds.origin.x, bounds.size.width, position.x) * 360.;
            }
        }
        self.show_hex(window, cx);
        cx.emit(ColorPicked(self.hsv.to_hex()));
        cx.notify();
    }
}

fn render_knob(theme: &DerivedTheme) -> Div {
    div()
        .absolute()
        .size(px(KNOB_SIZE))
        .rounded_full()
        .border_2()
        .border_color(white())
        .shadow(vec![
            BoxShadow {
                color: black().opacity(0.45),
                offset: point(px(0.), px(0.)),
                blur_radius: px(0.),
                spread_radius: px(1.),
                inset: false,
            },
            BoxShadow {
                color: black().opacity(0.5),
                offset: point(px(0.), px(1.)),
                blur_radius: px(3.),
                spread_radius: px(0.),
                inset: false,
            },
        ])
        .bg(theme.bg_surface.alpha(0.))
}

impl Render for ColorPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let hue_color = rgb(u32::from_str_radix(
            Hsv {
                saturation: 1.,
                value: 1.,
                ..self.hsv
            }
            .to_hex()
            .trim_start_matches('#'),
            16,
        )
        .unwrap_or(0xff0000));
        let preview =
            rgb(u32::from_str_radix(self.hsv.to_hex().trim_start_matches('#'), 16).unwrap_or(0));
        let half = px(KNOB_SIZE / 2.);
        div()
            .id("color-picker")
            .debug_selector(|| "color-picker".into())
            .w(px(WIDTH))
            .p_3()
            .rounded(px(12.))
            .bg(theme.bg_surface)
            .border_1()
            .border_color(theme.border_subtle)
            .shadow(vec![BoxShadow {
                color: black().opacity(0.55),
                offset: point(px(0.), px(16.)),
                blur_radius: px(44.),
                spread_radius: px(0.),
                inset: false,
            }])
            .occlude()
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<PickerDrag>, window, cx| {
                    let handle = *event.drag(cx);
                    this.pick(handle, event.event.position, window, cx);
                }),
            )
            .child(
                div()
                    .id("color-picker-area")
                    .debug_selector(|| "color-picker-area".into())
                    .relative()
                    .h(px(AREA_HEIGHT))
                    .rounded(px(9.))
                    .overflow_hidden()
                    .cursor_crosshair()
                    .bg(hue_color)
                    .child(self.area_bounds.probe())
                    .child(div().absolute().inset_0().bg(linear_gradient(
                        90.,
                        linear_color_stop(white(), 0.),
                        linear_color_stop(white().opacity(0.), 1.),
                    )))
                    .child(div().absolute().inset_0().bg(linear_gradient(
                        0.,
                        linear_color_stop(black(), 0.),
                        linear_color_stop(black().opacity(0.), 1.),
                    )))
                    .child(
                        render_knob(&theme)
                            .left(relative(self.hsv.saturation))
                            .top(relative(1. - self.hsv.value))
                            .ml(-half)
                            .mt(-half),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, window, cx| {
                            this.pick(PickerDrag::Area, event.position, window, cx)
                        }),
                    )
                    .on_drag(PickerDrag::Area, |_, _, _, cx| cx.new(|_| EmptyDragView)),
            )
            .child(
                div()
                    .id("color-picker-bar")
                    .debug_selector(|| "color-picker-bar".into())
                    .relative()
                    .h(px(BAR_HEIGHT))
                    .mt(px(11.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .child(self.bar_bounds.probe())
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .rounded(px(7.))
                            .overflow_hidden()
                            .children(HUE_STOPS.windows(2).map(|pair| {
                                div().flex_1().h_full().bg(linear_gradient(
                                    90.,
                                    linear_color_stop(rgb(pair[0]), 0.),
                                    linear_color_stop(rgb(pair[1]), 1.),
                                ))
                            })),
                    )
                    .child(
                        render_knob(&theme)
                            .left(relative(self.hsv.hue / 360.))
                            .top(relative(0.5))
                            .ml(-half)
                            .mt(-half),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, window, cx| {
                            this.pick(PickerDrag::Bar, event.position, window, cx)
                        }),
                    )
                    .on_drag(PickerDrag::Bar, |_, _, _, cx| cx.new(|_| EmptyDragView)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .mt(px(11.))
                    .child(
                        div()
                            .size(px(26.))
                            .flex_shrink_0()
                            .rounded(px(7.))
                            .bg(preview)
                            .border_1()
                            .border_color(theme.border_subtle),
                    )
                    .child(
                        div()
                            .id("color-picker-hex")
                            .debug_selector(|| "color-picker-hex".into())
                            .flex_1()
                            .min_w_0()
                            .px_2()
                            .py(px(2.))
                            .rounded(px(7.))
                            .bg(theme.bg_inset)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .font_family(MONO)
                            .font_weight(TypeRole::BodyMedium.weight())
                            .text_size(px(12.5))
                            .text_color(theme.text_primary)
                            .child(
                                Input::new(&self.input)
                                    .appearance(false)
                                    .bordered(false)
                                    .focus_bordered(false),
                            ),
                    ),
            )
    }
}
