use std::rc::Rc;

use gpui_kit::*;
use sone_services::mcp::McpStatus;

use super::{format_client_config, mask_url, CopyTarget, McpTab};
use crate::appearance::DerivedTheme;
use crate::icon_button::IconButton;
use crate::settings_sheet::controls::{render_status_banner, ActionButton, BannerTone, ButtonKind};
use crate::settings_sheet::network::render_label;
use crate::signal_path::MONO;

fn render_card(theme: &DerivedTheme) -> Div {
    div()
        .mb_4()
        .px(px(13.))
        .rounded(px(11.))
        .border_1()
        .border_color(theme.border_subtle)
        .bg(theme.bg_inset)
}

fn render_note(id: &'static str, text: impl Into<SharedString>, color: Rgba) -> Div {
    div()
        .debug_selector(move || id.into())
        .mt(px(6.))
        .text_size(px(11.))
        .text_color(color)
        .child(text.into())
}

fn render_detail_row(label: &'static str, value: impl IntoElement, theme: &DerivedTheme) -> Div {
    div()
        .flex()
        .items_center()
        .gap_3()
        .py(px(9.))
        .child(
            div()
                .w(px(76.))
                .flex_shrink_0()
                .text_size(px(11.))
                .text_color(theme.text_muted)
                .child(label),
        )
        .child(div().flex_1().min_w_0().child(value))
}

fn render_mono(text: impl Into<SharedString>, theme: &DerivedTheme) -> Div {
    div()
        .min_w_0()
        .overflow_hidden()
        .text_ellipsis()
        .whitespace_nowrap()
        .font_family(MONO)
        .text_size(px(12.))
        .text_color(theme.text_primary)
        .child(text.into())
}

impl McpTab {
    fn render_copy_button(
        &self,
        id: &'static str,
        target: CopyTarget,
        cx: &mut Context<Self>,
    ) -> ActionButton {
        let tab = cx.entity();
        let label = match self.copy_feedback == Some(target) {
            true => "Copied",
            false => "Copy",
        };
        ActionButton::new(
            id,
            label,
            ButtonKind::Outlined,
            Rc::new(move |_, cx| tab.update(cx, |tab, cx| tab.copy(target, cx))),
        )
        .compact()
    }

    fn render_connection(&self, url: &str, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let tab = cx.entity();
        let (eye, tooltip) = match self.is_token_shown {
            true => ("icons/eye-off.svg", "Hide token"),
            false => ("icons/eye.svg", "Reveal token"),
        };
        let display_url = mask_url(url, self.is_token_shown);
        let port = url
            .split('/')
            .nth(2)
            .and_then(|host| host.rsplit(':').next())
            .unwrap_or_default();
        let url_value = div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                render_mono(display_url, theme)
                    .debug_selector(|| "mcp-url".into())
                    .flex_1(),
            )
            .child(
                IconButton::new("mcp-reveal", eye)
                    .selector("mcp-reveal")
                    .tooltip(tooltip)
                    .with_active(self.is_token_shown)
                    .on_click(move |_, _, cx| tab.update(cx, |tab, cx| tab.toggle_token(cx))),
            )
            .child(self.render_copy_button("mcp-copy-url", CopyTarget::Url, cx));
        div()
            .child(render_label("Connection details", theme))
            .child(
                render_card(theme)
                    .py(px(2.))
                    .child(render_detail_row(
                        "Transport",
                        render_mono("Streamable HTTP", theme),
                        theme,
                    ))
                    .child(render_detail_row("URL", url_value, theme))
                    .child(render_detail_row(
                        "Port",
                        render_mono(port.to_string(), theme),
                        theme,
                    )),
            )
    }

    fn render_client_config(&self, url: &str, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let snippet = format_client_config(&mask_url(url, self.is_token_shown));
        let lines = snippet.lines().map(|line| {
            div()
                .whitespace_nowrap()
                .child(SharedString::from(line.replace(' ', "\u{a0}")))
        });
        div()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(render_label("Client config", theme))
                    .child(self.render_copy_button("mcp-copy-config", CopyTarget::ClientConfig, cx)),
            )
            .child(
                render_card(theme)
                    .mt(px(6.))
                    .mb_2()
                    .py_3()
                    .debug_selector(|| "mcp-client-config".into())
                    .font_family(MONO)
                    .text_size(px(11.5))
                    .line_height(relative(1.5))
                    .text_color(theme.text_secondary)
                    .overflow_hidden()
                    .children(lines),
            )
            .child(
                div()
                    .mb_4()
                    .text_size(px(11.))
                    .text_color(theme.text_muted)
                    .child("Standard mcpServers format. Paste it into Claude, Cursor, Cline, Windsurf, or any MCP client."),
            )
    }

    fn render_regenerate(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let tab = cx.entity();
        let host = self.host.read(cx);
        let error = host
            .regeneration_error()
            .map(|message| render_note("mcp-regenerate-error", message.to_string(), theme.error));
        div()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        ActionButton::new(
                            "mcp-regenerate",
                            "Regenerate token",
                            ButtonKind::Outlined,
                            Rc::new(move |_, cx| {
                                tab.update(cx, |tab, cx| tab.set_confirming(true, cx))
                            }),
                        )
                        .compact(),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme.text_muted)
                            .child("Disconnects connected clients"),
                    ),
            )
            .children(error)
    }

    pub(super) fn render_panel(
        &self,
        is_enabled: bool,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let status = self.host.read(cx).status().clone();
        let address = format!("127.0.0.1:{}", self.settings.read(cx).get().mcp_port);
        let (message, tone) = match (&status, is_enabled) {
            (McpStatus::Failed { .. }, _) => ("Server error", BannerTone::Error),
            (McpStatus::Running { .. }, _) => ("Running", BannerTone::Active),
            (McpStatus::Stopped, true) => ("Starting…", BannerTone::Idle),
            (McpStatus::Stopped, false) => ("Stopped", BannerTone::Idle),
        };
        let banner = render_status_banner(
            ("mcp-banner", "mcp-banner-message"),
            address,
            message,
            tone,
            theme,
        );
        let panel = div()
            .px_4()
            .py_4()
            .border_t_1()
            .border_color(theme.border_subtle)
            .child(banner);
        match status {
            McpStatus::Running { url } => panel
                .child(self.render_connection(&url, theme, cx))
                .child(self.render_client_config(&url, theme, cx))
                .child(self.render_regenerate(theme, cx)),
            McpStatus::Failed { message } => panel.child(render_note(
                "mcp-error",
                format!("{message}. Toggle the server off and on to retry."),
                theme.error,
            )),
            McpStatus::Stopped => panel.child(render_note(
                "mcp-hint",
                match is_enabled {
                    true => "Starting the server…",
                    false => "Enable the server to get a connection URL.",
                },
                theme.text_muted,
            )),
        }
    }
}
