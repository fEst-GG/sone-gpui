use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::view::{
    render_cancel, render_error, render_open_button, DISABLED_OPACITY, HOVER_OPACITY,
};
use super::Login;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::settings_sheet::controls::TextField;

impl Login {
    pub(super) fn render_redirect_form(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let Some(inputs) = &self.inputs else {
            return div();
        };
        let has_text = !inputs.redirect_url.read(cx).value().trim().is_empty();
        let field =
            div()
                .mt_2()
                .flex()
                .gap_2()
                .child(div().flex_1().min_w_0().child(
                    TextField::new("login-redirect-url", &inputs.redirect_url).text_size(13.),
                ))
                .child(
                    div()
                        .id("login-paste-redirect")
                        .debug_selector(|| "login-paste-redirect".into())
                        .group("login-paste-redirect")
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .px_3()
                        .py_2()
                        .rounded_lg()
                        .bg(theme.hl_med)
                        .hover(|style| style.bg(theme.bg_inset))
                        .cursor_pointer()
                        .on_click(
                            cx.listener(|this, _, window, cx| this.paste_redirect_url(window, cx)),
                        )
                        .child(
                            svg()
                                .path("icons/clipboard-paste.svg")
                                .size(px(16.))
                                .text_color(theme.text_muted)
                                .group_hover("login-paste-redirect", |style| {
                                    style.text_color(theme.text_primary)
                                }),
                        ),
                );
        let complete_button = div()
            .id("login-complete")
            .debug_selector(|| "login-complete".into())
            .flex_1()
            .px_4()
            .py(px(10.))
            .rounded_full()
            .bg(theme.accent)
            .text_size(px(13.))
            .font_weight(TypeRole::LabelLarge.emphasized_weight())
            .text_color(theme.on_accent)
            .text_center()
            .map(|this| match has_text {
                true => this
                    .cursor_pointer()
                    .hover(|style| style.opacity(HOVER_OPACITY))
                    .on_click(cx.listener(|this, _, _, cx| this.submit_redirect_url(cx))),
                false => this.opacity(DISABLED_OPACITY).cursor_not_allowed(),
            })
            .child("Complete Login");
        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .p_5()
                    .rounded_xl()
                    .border_1()
                    .border_color(theme.border_subtle)
                    .bg(theme.bg_overlay)
                    .text_left()
                    .child(render_step(
                        "1",
                        "Log in to TIDAL in your browser",
                        render_note("A browser window should have opened.", theme),
                        theme,
                    ))
                    .child(render_step(
                        "2",
                        "Copy the redirect URL",
                        render_note(
                            "After login you'll see an \"Oops\" page. Copy the full URL.",
                            theme,
                        ),
                        theme,
                    ))
                    .child(render_step("3", "Paste the URL here", field, theme)),
            )
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(
                        render_open_button("login-reopen", "Open TIDAL Login", theme)
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| this.reopen_authorize_url(cx))),
                    )
                    .child(complete_button),
            )
            .child(render_cancel(theme, cx))
            .when_some(self.error.clone(), |this, error| {
                this.child(render_error(error, false, false, cx).mt_0())
            })
    }
}

fn render_step(
    number: &'static str,
    title: &'static str,
    content: Div,
    theme: &DerivedTheme,
) -> Div {
    div()
        .flex()
        .items_start()
        .gap_3()
        .child(
            div()
                .flex_shrink_0()
                .mt(px(2.))
                .size(px(28.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(theme.accent.alpha(0.2))
                .text_size(px(13.))
                .font_weight(TypeRole::LabelLarge.emphasized_weight())
                .text_color(theme.accent)
                .child(number),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(14.))
                        .line_height(px(21.))
                        .font_weight(TypeRole::LabelLarge.weight())
                        .text_color(theme.text_primary)
                        .child(title),
                )
                .child(content),
        )
}

fn render_note(text: &'static str, theme: &DerivedTheme) -> Div {
    div()
        .mt_1()
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(theme.text_faint)
        .child(text)
}
