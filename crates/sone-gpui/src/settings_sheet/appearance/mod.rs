mod color_row;
mod hsv;
mod motion;
#[cfg(test)]
mod motion_tests;
mod picker;
mod presets;
mod preview;
mod save;
#[cfg(test)]
mod tests;

use gpui_kit::component::input::{InputEvent, InputState};
use std::time::Duration;

use gpui_kit::*;

use super::controls::{ActionButton, ButtonKind};
use crate::appearance::{
    apply_colors, derive_theme, render_tracked_line, ActiveColors, DerivedTheme, ThemeReloaded,
    ThemeWatcher, TypeRole, DEFAULT_THEME,
};
use crate::pages::measure::MeasuredBounds;
use motion::MotionSection;
use picker::{ColorPicked, ColorPicker};
use preview::render_preview;

const COLOR_LENGTH: usize = 7;
const SECTION_GAP: f32 = 30.;
const PICKER_SAVE_DELAY: Duration = Duration::from_millis(300);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Accent,
    Background,
}

struct OpenPicker {
    target: Target,
    view: Entity<ColorPicker>,
    _subscription: Subscription,
}

struct ColorInputs {
    accent: Entity<InputState>,
    background: Entity<InputState>,
}

pub struct AppearanceTab {
    accent: String,
    background: String,
    inputs: Option<ColorInputs>,
    picker: Option<OpenPicker>,
    accent_swatch: MeasuredBounds,
    background_swatch: MeasuredBounds,
    save_task: Option<Task<()>>,
    motion: Entity<MotionSection>,
    _subscriptions: Vec<Subscription>,
}

fn is_partial_color(text: &str) -> bool {
    let Some(digits) = text.strip_prefix('#') else {
        return false;
    };
    text.len() <= COLOR_LENGTH && digits.chars().all(|digit| digit.is_ascii_hexdigit())
}

impl AppearanceTab {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let colors = ActiveColors::read(cx);
        let release = cx.on_release(|this, cx| this.flush_pending_save(cx));
        Self {
            accent: colors.accent,
            background: colors.bg_base,
            inputs: None,
            picker: None,
            accent_swatch: MeasuredBounds::default(),
            background_swatch: MeasuredBounds::default(),
            save_task: None,
            motion: cx.new(MotionSection::new),
            _subscriptions: vec![release],
        }
    }

    fn open_inputs(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<InputState>, Entity<InputState>) {
        if let Some(inputs) = &self.inputs {
            return (inputs.accent.clone(), inputs.background.clone());
        }
        let (accent, background) = (self.accent.clone(), self.background.clone());
        let inputs = ColorInputs {
            accent: cx.new(|cx| InputState::new(window, cx).default_value(accent)),
            background: cx.new(|cx| InputState::new(window, cx).default_value(background)),
        };
        for (target, input) in [
            (Target::Accent, inputs.accent.clone()),
            (Target::Background, inputs.background.clone()),
        ] {
            let subscription = cx.subscribe_in(
                &input,
                window,
                move |this, input, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.read_input(target, input, window, cx);
                    }
                },
            );
            self._subscriptions.push(subscription);
        }
        if let Some(watcher) = ThemeWatcher::global(cx) {
            let subscription = cx.subscribe_in(
                &watcher,
                window,
                |this, _, _: &ThemeReloaded, window, cx| this.adopt_active_colors(window, cx),
            );
            self._subscriptions.push(subscription);
        }
        let pair = (inputs.accent.clone(), inputs.background.clone());
        self.inputs = Some(inputs);
        pair
    }

    fn adopt_active_colors(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let colors = ActiveColors::read(cx);
        self.save_task = None;
        self.accent = colors.accent;
        self.background = colors.bg_base;
        for target in [Target::Accent, Target::Background] {
            let text = self.borrow_color(target).clone();
            if let Some(input) = self.find_input(target) {
                input.update(cx, |input, cx| input.set_value(text, window, cx));
            }
        }
        self.sync_picker(window, cx);
        cx.notify();
    }

    fn borrow_color(&mut self, target: Target) -> &mut String {
        match target {
            Target::Accent => &mut self.accent,
            Target::Background => &mut self.background,
        }
    }

    fn find_input(&self, target: Target) -> Option<&Entity<InputState>> {
        self.inputs.as_ref().map(|inputs| match target {
            Target::Accent => &inputs.accent,
            Target::Background => &inputs.background,
        })
    }

    fn read_input(
        &mut self,
        target: Target,
        input: &Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = input.read(cx).value().to_string();
        if text == *self.borrow_color(target) {
            return;
        }
        if !is_partial_color(&text) {
            let previous = self.borrow_color(target).clone();
            input.update(cx, |input, cx| input.set_value(previous, window, cx));
            return;
        }
        *self.borrow_color(target) = text.clone();
        if text.len() == COLOR_LENGTH {
            self.apply(Duration::ZERO, window, cx);
        }
        cx.notify();
    }

    fn apply(&mut self, delay: Duration, window: &mut Window, cx: &mut Context<Self>) {
        apply_colors(&self.accent, &self.background, cx);
        cx.refresh_windows();
        self.sync_picker(window, cx);
        self.schedule_save(delay, cx);
    }

    fn sync_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &self.picker else {
            return;
        };
        let hex = match open.target {
            Target::Accent => self.accent.clone(),
            Target::Background => self.background.clone(),
        };
        open.view
            .update(cx, |picker, cx| picker.set_color(&hex, window, cx));
    }

    fn choose(
        &mut self,
        accent: &str,
        background: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.accent = accent.to_string();
        self.background = background.to_string();
        for target in [Target::Accent, Target::Background] {
            let text = self.borrow_color(target).clone();
            if let Some(input) = self.find_input(target) {
                input.update(cx, |input, cx| input.set_value(text, window, cx));
            }
        }
        self.apply(Duration::ZERO, window, cx);
        cx.notify();
    }

    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.choose(DEFAULT_THEME.accent, DEFAULT_THEME.bg_base, window, cx);
    }

    fn toggle_picker(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .picker
            .as_ref()
            .is_some_and(|open| open.target == target)
        {
            self.picker = None;
            cx.notify();
            return;
        }
        let hex = self.borrow_color(target).clone();
        let view = cx.new(|cx| ColorPicker::new(&hex, window, cx));
        let subscription = cx.subscribe_in(
            &view,
            window,
            move |this, _, event: &ColorPicked, window, cx| {
                *this.borrow_color(target) = event.0.clone();
                if let Some(input) = this.find_input(target) {
                    let text = event.0.clone();
                    input.update(cx, |input, cx| input.set_value(text, window, cx));
                }
                this.apply(PICKER_SAVE_DELAY, window, cx);
                cx.notify();
            },
        );
        self.picker = Some(OpenPicker {
            target,
            view,
            _subscription: subscription,
        });
        cx.notify();
    }

    fn close_picker_outside(
        &mut self,
        target: Target,
        position: &Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let swatch = match target {
            Target::Accent => &self.accent_swatch,
            Target::Background => &self.background_swatch,
        };
        if swatch.contains(position) {
            return;
        }
        self.picker = None;
        cx.notify();
    }
}

fn render_label(text: &str, theme: &DerivedTheme) -> Div {
    div()
        .mb(px(12.))
        .font_weight(TypeRole::LabelLarge.emphasized_weight())
        .text_color(theme.text_faint)
        .child(render_tracked_line(&text.to_uppercase(), 10.5, 0.1333))
}

impl Render for AppearanceTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let (accent_input, background_input) = self.open_inputs(window, cx);
        let preview = derive_theme(&self.accent, &self.background);
        let tab = cx.entity();
        div()
            .child(render_label("Presets", &theme))
            .child(self.render_presets(&theme, cx))
            .child(
                div()
                    .relative()
                    .mt(px(SECTION_GAP))
                    .child(render_label("Custom", &theme))
                    .child(self.render_color_row(Target::Accent, &accent_input, &theme, cx))
                    .child(div().mt(px(11.)).child(self.render_color_row(
                        Target::Background,
                        &background_input,
                        &theme,
                        cx,
                    )))
                    .child(
                        div()
                            .mt(px(SECTION_GAP))
                            .child(render_label("Preview", &theme)),
                    )
                    .child(render_preview(&preview))
                    .child(div().mt(px(18.)).flex().child(ActionButton::new(
                        "theme-reset",
                        "Reset to default",
                        ButtonKind::Quiet,
                        std::rc::Rc::new(move |window, cx| {
                            tab.update(cx, |tab, cx| tab.reset(window, cx))
                        }),
                    ))),
            )
            .child(self.motion.clone())
    }
}
