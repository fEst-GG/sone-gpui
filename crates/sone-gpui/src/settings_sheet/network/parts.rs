use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::banner::{format_scheme, Banner};
use super::fields::Fields;
use super::NetworkTab;
use crate::appearance::{render_tracked_line, DerivedTheme, TypeRole};
use crate::settings_sheet::controls::DISABLED_OPACITY;
use crate::signal_path::MONO;

pub(in crate::settings_sheet) fn render_label(text: &str, theme: &DerivedTheme) -> Div {
    div()
        .mb(px(7.))
        .font_weight(TypeRole::LabelLarge.emphasized_weight())
        .text_color(theme.text_faint)
        .child(render_tracked_line(&text.to_uppercase(), 10., 0.09))
}

fn render_bare_input(input: &Entity<InputState>) -> Input {
    Input::new(input)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
}

fn render_auth_input(
    id: &'static str,
    input: &Entity<InputState>,
    is_focused: bool,
    theme: &DerivedTheme,
) -> impl IntoElement {
    let border = match is_focused {
        true => theme.accent.alpha(0.5),
        false => theme.border_subtle,
    };
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .flex_1()
        .min_w_0()
        .px(px(10.))
        .py(px(2.))
        .rounded_md()
        .bg(theme.bg_inset)
        .border_1()
        .border_color(border)
        .text_size(px(12.))
        .text_color(theme.text_primary)
        .child(render_bare_input(input))
}

impl NetworkTab {
    pub(super) fn render_configuration(
        &mut self,
        banner: &Banner,
        window: &mut Window,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let is_enabled = self.proxy.enabled;
        div()
            .px_4()
            .py_4()
            .border_t_1()
            .border_color(theme.border_subtle)
            .child(self.render_banner(banner, theme))
            .when(is_enabled, |this| {
                let fields = self.open_fields(window, cx);
                this.child(self.render_address(&fields, window, theme, cx))
                    .child(self.render_authentication(&fields, window, theme, cx))
                    .child(self.render_test_button(banner, theme, cx))
            })
    }

    fn render_address(
        &self,
        fields: &Fields,
        window: &Window,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let is_focused = fields.host.read(cx).focus_handle(cx).is_focused(window)
            || fields.port.read(cx).focus_handle(cx).is_focused(window);
        let border = match is_focused {
            true => theme.accent.alpha(0.55),
            false => theme.border_subtle,
        };
        let accent = theme.accent;
        div().child(render_label("Proxy address", theme)).child(
            div()
                .flex()
                .items_stretch()
                .rounded(px(10.))
                .border_1()
                .border_color(border)
                .bg(theme.bg_inset)
                .overflow_hidden()
                .font_family(MONO)
                .text_size(px(12.5))
                .text_color(theme.text_primary)
                .child(
                    div()
                        .id("proxy-protocol")
                        .debug_selector(|| "proxy-protocol".into())
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .px_3()
                        .border_r_1()
                        .border_color(theme.border_subtle)
                        .bg(accent.alpha(0.09))
                        .text_size(px(11.5))
                        .font_weight(TypeRole::LabelLarge.emphasized_weight())
                        .text_color(accent)
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_protocol(cx)))
                        .child(format_scheme(&self.proxy.proxy_type).to_uppercase())
                        .child(
                            svg()
                                .path("icons/chevron-down.svg")
                                .size(px(11.))
                                .text_color(accent.alpha(0.8)),
                        ),
                )
                .child(
                    div()
                        .id("proxy-host")
                        .debug_selector(|| "proxy-host".into())
                        .flex_1()
                        .min_w_0()
                        .px_3()
                        .py(px(2.))
                        .child(render_bare_input(&fields.host)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .text_color(theme.text_faint)
                        .child(":"),
                )
                .child(
                    div()
                        .id("proxy-port")
                        .debug_selector(|| "proxy-port".into())
                        .w(px(84.))
                        .px(px(4.))
                        .py(px(2.))
                        .border_l_1()
                        .border_color(theme.border_subtle)
                        .child(render_bare_input(&fields.port)),
                ),
        )
    }

    fn render_authentication(
        &self,
        fields: &Fields,
        window: &Window,
        theme: &DerivedTheme,
        cx: &App,
    ) -> Div {
        let is_focused =
            |input: &Entity<InputState>| input.read(cx).focus_handle(cx).is_focused(window);
        div()
            .mt(px(15.))
            .child(render_label("Authentication · optional", theme))
            .child(
                div()
                    .flex()
                    .gap(px(9.))
                    .child(render_auth_input(
                        "proxy-username",
                        &fields.username,
                        is_focused(&fields.username),
                        theme,
                    ))
                    .child(render_auth_input(
                        "proxy-password",
                        &fields.password,
                        is_focused(&fields.password),
                        theme,
                    )),
            )
    }

    fn render_test_button(
        &self,
        banner: &Banner,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_testing = *banner == Banner::Pending;
        let is_disabled = is_testing || self.proxy.host.trim().is_empty() || self.proxy.port == 0;
        let (primary, accent) = (theme.text_primary, theme.accent);
        div()
            .id("proxy-test")
            .debug_selector(|| "proxy-test".into())
            .mt(px(15.))
            .w_full()
            .py_2()
            .flex()
            .justify_center()
            .rounded_lg()
            .border_1()
            .border_color(theme.border_subtle)
            .text_size(px(12.))
            .font_weight(TypeRole::LabelLarge.emphasized_weight())
            .text_color(theme.text_secondary)
            .map(|this| match is_disabled {
                true => this.opacity(DISABLED_OPACITY).cursor_not_allowed(),
                false => this
                    .cursor_pointer()
                    .hover(move |style| style.text_color(primary).border_color(accent.alpha(0.5)))
                    .on_click(cx.listener(|this, _, _, cx| this.test_connection(cx))),
            })
            .child(match is_testing {
                true => "Testing…",
                false => "Test connection",
            })
    }
}
