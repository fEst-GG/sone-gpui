use std::time::Duration;

use gpui_kit::*;

use super::{ActionButton, ButtonKind, Handler};
use crate::appearance::{ease_out, DerivedTheme, TypeRole};

const FADE_DURATION: Duration = Duration::from_millis(200);
const PANEL_DURATION: Duration = Duration::from_millis(220);
const PANEL_OFFSET: f32 = 10.;

#[derive(IntoElement)]
pub struct ConfirmPrompt {
    id: &'static str,
    title: SharedString,
    message: &'static str,
    cancel_label: &'static str,
    confirm_label: &'static str,
    on_cancel: Handler,
    on_confirm: Handler,
}

impl ConfirmPrompt {
    pub fn new(
        id: &'static str,
        title: impl Into<SharedString>,
        message: &'static str,
        (cancel_label, confirm_label): (&'static str, &'static str),
        (on_cancel, on_confirm): (Handler, Handler),
    ) -> Self {
        Self {
            id,
            title: title.into(),
            message,
            cancel_label,
            confirm_label,
            on_cancel,
            on_confirm,
        }
    }
}

impl RenderOnce for ConfirmPrompt {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let id = self.id;
        let (on_backdrop, on_escape) = (self.on_cancel.clone(), self.on_cancel.clone());
        let panel = div()
            .id("confirm-prompt-panel")
            .debug_selector(move || format!("{id}-panel"))
            .w(relative(0.9))
            .max_w(px(400.))
            .p_6()
            .rounded_xl()
            .border_1()
            .border_color(theme.border_subtle)
            .bg(theme.bg_elevated)
            .shadow_2xl()
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .mb_2()
                    .text_size(px(18.))
                    .line_height(px(28.))
                    .font_weight(TypeRole::TitleMedium.weight())
                    .text_color(theme.text_primary)
                    .child(self.title),
            )
            .child(
                div()
                    .mb_6()
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .font_weight(TypeRole::BodyMedium.weight())
                    .text_color(theme.text_secondary)
                    .child(self.message),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_3()
                    .child(
                        ActionButton::new(
                            "confirm-prompt-cancel",
                            self.cancel_label,
                            ButtonKind::Quiet,
                            self.on_cancel,
                        )
                        .autofocused(),
                    )
                    .child(ActionButton::new(
                        "confirm-prompt-confirm",
                        self.confirm_label,
                        ButtonKind::Accent,
                        self.on_confirm,
                    )),
            )
            .with_animation(
                "confirm-prompt-panel",
                Animation::new(PANEL_DURATION).with_easing(ease_out),
                |this, progress| {
                    this.opacity(progress)
                        .relative()
                        .top(px(PANEL_OFFSET * (1. - progress)))
                },
            );
        div()
            .id(id)
            .debug_selector(move || id.to_string())
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(black().opacity(0.6))
            .occlude()
            .on_click(move |_, window, cx| on_backdrop(window, cx))
            .on_key_down(move |event, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    on_escape(window, cx);
                }
            })
            .child(panel)
            .with_animation(
                "confirm-prompt-fade",
                Animation::new(FADE_DURATION).with_easing(ease_out),
                |this, progress| this.opacity(progress),
            )
    }
}
