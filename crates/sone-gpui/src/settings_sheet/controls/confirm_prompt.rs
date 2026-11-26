use gpui_kit::*;

use super::{ActionButton, ButtonKind, Handler};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::modal::Modal;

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
        let on_cancel = self.on_cancel.clone();
        Modal::new(id, move |window, cx| on_cancel(window, cx))
            .panel(move |panel| {
                panel
                    .debug_selector(move || format!("{id}-panel"))
                    .w(relative(0.9))
                    .max_w(px(400.))
                    .p_6()
            })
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
    }
}
