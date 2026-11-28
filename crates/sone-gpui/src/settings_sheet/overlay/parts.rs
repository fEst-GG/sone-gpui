use std::rc::Rc;

use gpui_kit::component::input::InputState;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sone_services::overlay::OverlayStatus;

use super::{Field, OverlayTab};
use crate::appearance::DerivedTheme;
use crate::settings_sheet::controls::{
    render_status_banner, ActionButton, BannerTone, ButtonKind, TextField,
};
use crate::settings_sheet::network::render_label;
use crate::signal_path::MONO;

fn render_hint(text: impl Into<SharedString>, theme: &DerivedTheme) -> Div {
    div()
        .mt(px(6.))
        .text_size(px(11.))
        .text_color(theme.text_muted)
        .child(text.into())
}

fn render_error(id: &'static str, text: &str, theme: &DerivedTheme) -> Div {
    div()
        .debug_selector(move || id.to_string())
        .mt(px(6.))
        .text_size(px(11.))
        .text_color(theme.error)
        .child(text.to_string())
}

impl OverlayTab {
    fn render_banner(
        &self,
        status: &OverlayStatus,
        is_enabled: bool,
        address: String,
        theme: &DerivedTheme,
    ) -> Div {
        let (message, tone) = match (status, is_enabled) {
            (OverlayStatus::Failed { .. }, _) => ("Server error", BannerTone::Error),
            (OverlayStatus::Running { .. }, _) => ("Running", BannerTone::Active),
            (OverlayStatus::Stopped, true) => ("Starting…", BannerTone::Idle),
            (OverlayStatus::Stopped, false) => ("Stopped", BannerTone::Idle),
        };
        let selectors = ("overlay-banner", "overlay-banner-message");
        render_status_banner(selectors, address, message, tone, theme)
    }

    fn render_url(&self, url: String, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let tab = cx.entity();
        let copy_url = url.clone();
        let label = match self.is_copied {
            true => "Copied",
            false => "Copy",
        };
        let card = || {
            div()
                .mb_4()
                .px(px(13.))
                .rounded(px(11.))
                .border_1()
                .border_color(theme.border_subtle)
                .bg(theme.bg_inset)
        };
        div()
            .child(render_label("Browser source URL", theme))
            .child(
                card().py(px(10.)).child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .debug_selector(|| "overlay-url".into())
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .font_family(MONO)
                                .text_size(px(12.))
                                .text_color(theme.text_primary)
                                .child(url),
                        )
                        .child(
                            ActionButton::new(
                                "overlay-copy",
                                label,
                                ButtonKind::Outlined,
                                Rc::new(move |_, cx| {
                                    let url = copy_url.clone();
                                    tab.update(cx, |tab, cx| tab.copy_url(url, cx))
                                }),
                            )
                            .compact(),
                        ),
                ),
            )
            .child(
                card()
                    .py_3()
                    .text_size(px(11.5))
                    .line_height(relative(1.6))
                    .text_color(theme.text_secondary)
                    .child("In OBS: Sources → + → Browser. Paste the URL above and set the size to 400 × 120."),
            )
    }

    fn render_input_row(
        &self,
        field: Field,
        id: &'static str,
        input: &Entity<InputState>,
        width: Option<f32>,
        cx: &mut Context<Self>,
    ) -> Div {
        let apply_id = match field {
            Field::Host => "overlay-host-apply",
            Field::Port => "overlay-port-apply",
        };
        let tab = cx.entity();
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .when_some(width, |this, width| this.w(px(width)))
                    .when(width.is_none(), |this| this.flex_1())
                    .child(TextField::new(id, input)),
            )
            .child(
                ActionButton::new(
                    apply_id,
                    "Apply",
                    ButtonKind::Outlined,
                    Rc::new(move |_, cx| tab.update(cx, |tab, cx| tab.apply(field, cx))),
                )
                .compact(),
            )
    }

    pub(super) fn render_panel(
        &self,
        host: &Entity<InputState>,
        port: &Entity<InputState>,
        is_enabled: bool,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let status = self.overlay.read(cx).status().clone();
        let stored = self.settings.read(cx).get();
        let address = format!("{}:{}/overlay", stored.overlay_host, stored.overlay_port);
        let details = match &status {
            OverlayStatus::Running { url } => self.render_url(url.clone(), theme, cx),
            OverlayStatus::Failed { message } => render_error("overlay-error", message, theme)
                .mb_4()
                .child(" Fix the setting below or toggle the overlay off and on."),
            OverlayStatus::Stopped => render_hint(
                match is_enabled {
                    true => "Starting the server…",
                    false => "Enable the overlay to get a URL for OBS.",
                },
                theme,
            )
            .mb_4(),
        };
        div()
            .px_4()
            .py_4()
            .border_t_1()
            .border_color(theme.border_subtle)
            .child(self.render_banner(&status, is_enabled, address, theme))
            .child(details)
            .child(render_label("Network interface", theme))
            .child(self.render_input_row(Field::Host, "overlay-host", host, None, cx))
            .children(
                self.host_error
                    .map(|error| render_error("overlay-host-error", error, theme)),
            )
            .child(render_hint(
                "127.0.0.1 = local only · 0.0.0.0 = all interfaces (accessible on LAN)",
                theme,
            ))
            .child(div().h_4())
            .child(render_label("Port", theme))
            .child(self.render_input_row(Field::Port, "overlay-port", port, Some(110.), cx))
            .children(
                self.port_error
                    .map(|error| render_error("overlay-port-error", error, theme)),
            )
            .child(render_hint(
                "Default: 5578. Changing the port restarts the server.",
                theme,
            ))
    }
}
