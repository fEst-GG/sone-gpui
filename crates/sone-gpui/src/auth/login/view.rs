use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme, Icon, Sizable};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{Login, Step, View};
use crate::appearance::{DerivedTheme, TypeRole};

const RED_200: u32 = 0xffc9c9;
const RED_300: u32 = 0xffa2a2;
const DISABLED_OPACITY: f32 = 0.4;
const HOVER_OPACITY: f32 = 0.92;
pub(super) const RED_400: u32 = 0xff6467;
const RED_700: u32 = 0xc10007;
const RED_900: u32 = 0x82181a;
const AMBER_300: u32 = 0xffd230;
const AMBER_400: u32 = 0xffb900;

impl Login {
    fn render_idle(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        div()
            .child(
                div()
                    .mb_6()
                    .text_size(px(18.))
                    .line_height(px(28.))
                    .font_weight(TypeRole::BodyLarge.weight())
                    .text_color(theme.text_muted)
                    .child("Connect your TIDAL account"),
            )
            .when_some(self.error.clone(), |this, error| {
                this.child(render_error(error, true, self.has_credential_error, cx))
            })
            .child(match self.step {
                Step::CodeRequest => {
                    render_status_row("Starting device authorization...", px(24.), theme).py_6()
                }
                _ => div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        div()
                            .mb_5()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .font_weight(TypeRole::BodySmall.weight())
                            .text_color(theme.text_faint)
                            .child("Get a 6-character code and enter it on link.tidal.com."),
                    )
                    .child(
                        render_primary_button("get-login-code", "Get Login Code", theme).on_click(
                            cx.listener(|this, _, _, cx| this.start_embedded_login_code(cx)),
                        ),
                    )
                    .child(div().mt_3().h(px(18.))),
            })
            .child(
                div()
                    .mt(px(28.))
                    .pt_4()
                    .border_t_1()
                    .border_color(theme.border_subtle.alpha(0.4))
                    .child(
                        div()
                            .id("login-custom-credentials")
                            .debug_selector(|| "login-custom-credentials".into())
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(4.))
                            .text_size(px(12.))
                            .text_color(theme.text_faint)
                            .hover(|style| style.text_color(theme.text_muted))
                            .cursor_pointer()
                            .on_click(
                                cx.listener(|this, _, _, cx| this.show_view(View::Advanced, cx)),
                            )
                            .child("Use custom credentials")
                            .child(
                                svg()
                                    .path("icons/chevron-right.svg")
                                    .size(px(13.))
                                    .text_color(theme.text_faint),
                            ),
                    ),
            )
    }

    fn render_device_pending(
        &self,
        user_code: SharedString,
        verification_uri: SharedString,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let mono_font = cx.theme().mono_font_family.clone();
        let uri_to_open = verification_uri.clone();
        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(
                div()
                    .text_left()
                    .bg(theme.bg_overlay)
                    .rounded_xl()
                    .p_6()
                    .border_1()
                    .border_color(theme.border_subtle)
                    .child(
                        div()
                            .mb_4()
                            .text_size(px(14.))
                            .font_weight(TypeRole::BodyMedium.weight())
                            .text_color(theme.text_muted)
                            .child("Enter this code:"),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_center()
                            .gap(px(10.8))
                            .py_3()
                            .font_family(mono_font)
                            .text_size(px(36.))
                            .line_height(px(40.))
                            .font_weight(TypeRole::DisplaySmall.emphasized_weight())
                            .text_color(theme.text_primary)
                            .children(user_code.chars().map(|c| div().child(c.to_string()))),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_center()
                            .mt_2()
                            .mb_4()
                            .text_size(px(13.))
                            .font_weight(TypeRole::BodySmall.weight())
                            .text_color(theme.text_faint)
                            .child(verification_uri.clone()),
                    )
                    .child(
                        div()
                            .id("open-verification-uri")
                            .debug_selector(|| "open-verification-uri".into())
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap_2()
                            .px_4()
                            .py(px(10.))
                            .rounded_full()
                            .bg(theme.hl_med)
                            .hover(|style| style.bg(theme.bg_inset))
                            .cursor_pointer()
                            .text_size(px(13.))
                            .font_weight(TypeRole::LabelLarge.weight())
                            .text_color(theme.text_primary)
                            .child(
                                svg()
                                    .path("icons/external-link.svg")
                                    .size(px(14.))
                                    .text_color(theme.text_primary),
                            )
                            .child(format!("Open {verification_uri}"))
                            .on_click(move |_, _, cx| cx.open_url(&uri_to_open)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .text_color(theme.text_faint)
                    .child(
                        Spinner::new()
                            .icon(Icon::default().path("icons/loader-circle.svg"))
                            .ease(linear)
                            .color(theme.text_faint.into())
                            .with_size(px(16.)),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(TypeRole::BodyMedium.weight())
                            .child("Waiting for authorization..."),
                    ),
            )
            .child(
                div()
                    .id("cancel-login")
                    .debug_selector(|| "cancel-login".into())
                    .text_size(px(12.))
                    .font_weight(TypeRole::LabelMedium.weight())
                    .text_color(theme.text_faint)
                    .hover(|style| style.text_color(theme.text_muted))
                    .cursor_pointer()
                    .child("Cancel")
                    .on_click(cx.listener(|this, _, _, cx| this.cancel(cx))),
            )
    }
}

impl Render for Login {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        self.ensure_inputs(window, cx);
        let body = match &self.step {
            Step::Idle | Step::CodeRequest if self.view == View::Advanced => {
                self.render_advanced(&theme, cx)
            }
            Step::Idle | Step::CodeRequest => self.render_idle(&theme, cx),
            Step::Importing => render_status_row("Importing session...", px(32.), &theme).py_8(),
            Step::DevicePending {
                user_code,
                verification_uri,
            } => {
                self.render_device_pending(user_code.clone(), verification_uri.clone(), &theme, cx)
            }
            Step::TokenExchange => {
                render_status_row("Loading your library...", px(32.), &theme).py_8()
            }
        };

        div()
            .relative()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.bg_base)
            .children(self.is_help_open.then(|| self.render_help(&theme, cx)))
            .child(
                div()
                    .id("login-card")
                    .debug_selector(|| "login-card".into())
                    .w_full()
                    .max_w(px(512.))
                    .mx_4()
                    .p_10()
                    .rounded_2xl()
                    .shadow_2xl()
                    .border_1()
                    .border_color(theme.border_subtle)
                    .bg(theme.bg_surface.alpha(0.6))
                    .text_center()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .mb_6()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                svg()
                                    .path("icons/sone-logo.svg")
                                    .w(px(40.))
                                    .h(px(48.))
                                    .text_color(theme.accent),
                            )
                            .child(
                                div()
                                    .text_size(px(36.))
                                    .line_height(px(40.))
                                    .font_weight(TypeRole::DisplaySmall.emphasized_weight())
                                    .text_color(theme.text_primary)
                                    .child("ONE"),
                            ),
                    )
                    .child(body),
            )
    }
}

pub(super) fn render_primary_button(
    id: &'static str,
    label: impl Into<SharedString>,
    theme: &DerivedTheme,
) -> Stateful<Div> {
    render_button(id, label, theme).hover(|style| style.opacity(HOVER_OPACITY))
}

fn render_button(
    id: &'static str,
    label: impl Into<SharedString>,
    theme: &DerivedTheme,
) -> Stateful<Div> {
    let accent = theme.accent;
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .w_full()
        .px_6()
        .py(px(14.))
        .rounded_full()
        .bg(accent)
        .shadow_xl()
        .cursor_pointer()
        .text_size(px(16.))
        .line_height(px(24.))
        .font_weight(TypeRole::LabelLarge.emphasized_weight())
        .text_color(theme.on_accent)
        .text_center()
        .child(label.into())
}

pub(super) fn render_method_button(
    id: &'static str,
    label: &'static str,
    is_enabled: bool,
    theme: &DerivedTheme,
) -> Stateful<Div> {
    render_button(id, label, theme)
        .py_3()
        .text_size(px(15.))
        .line_height(px(22.5))
        .map(|this| match is_enabled {
            true => this.hover(|style| style.opacity(HOVER_OPACITY)),
            false => this.opacity(DISABLED_OPACITY).cursor_not_allowed(),
        })
}

fn render_status_row(text: &'static str, spinner_size: Pixels, theme: &DerivedTheme) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_4()
        .child(
            Spinner::new()
                .icon(Icon::default().path("icons/loader-circle.svg"))
                .ease(linear)
                .color(theme.accent.into())
                .with_size(spinner_size),
        )
        .child(
            div()
                .text_size(px(14.))
                .font_weight(TypeRole::BodyMedium.weight())
                .text_color(theme.text_muted)
                .child(text),
        )
}

pub(super) fn render_error(
    error: SharedString,
    is_above: bool,
    has_credential_hint: bool,
    cx: &mut Context<Login>,
) -> Stateful<Div> {
    let action = match has_credential_hint {
        true => div()
            .id("use-custom-credentials")
            .debug_selector(|| "use-custom-credentials".into())
            .mt_3()
            .flex()
            .items_center()
            .gap_2()
            .text_size(px(13.))
            .text_color(rgb(AMBER_400))
            .hover(|style| style.text_color(rgb(AMBER_300)))
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| this.show_view(View::Advanced, cx)))
            .child(
                svg()
                    .path("icons/triangle-alert.svg")
                    .size(px(14.))
                    .text_color(rgb(AMBER_400)),
            )
            .child("Credentials may need updating — use custom credentials"),
        false => div()
            .id("dismiss-error")
            .debug_selector(|| "dismiss-error".into())
            .mt_2()
            .w_full()
            .text_center()
            .underline()
            .font_weight(TypeRole::LabelLarge.weight())
            .text_color(rgb(RED_300))
            .hover(|style| style.text_color(rgb(RED_200)))
            .cursor_pointer()
            .child("Dismiss")
            .on_click(cx.listener(|this, _, _, cx| {
                this.error = None;
                cx.notify();
            })),
    };
    div()
        .id("login-error")
        .debug_selector(|| "login-error".into())
        .when(is_above, |this| this.mb_6())
        .when(!is_above, |this| this.mt_5())
        .p_4()
        .rounded_lg()
        .border_1()
        .border_color(rgb(RED_700).alpha(0.5))
        .bg(rgb(RED_900).alpha(0.3))
        .text_color(rgb(RED_400))
        .text_size(px(14.))
        .line_height(px(20.))
        .font_weight(TypeRole::BodyMedium.weight())
        .text_left()
        .child(error)
        .child(action)
}
