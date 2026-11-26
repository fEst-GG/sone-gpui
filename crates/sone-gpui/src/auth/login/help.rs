use gpui_kit::*;

use super::Login;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::modal::{CloseButton, Modal};
use crate::signal_path::MONO;

const PARAGRAPHS: [&str; 3] = [
    "They are OAuth application credentials used to connect to TIDAL's API. Official TIDAL apps (Android, iOS, desktop) have these built in.",
    "SONE requires credentials from a native TIDAL application (such as the Android or desktop client). Credentials from the TIDAL Developer Portal (developer.tidal.com) will not work — those are for TIDAL's public catalog API, which is a different system that does not support authentication or streaming.",
    "SONE does not provide or endorse any specific method for obtaining credentials. You may find guidance by searching online.",
];
const DEVICE_CODE_NOTE: &str = "Device Code — works with Client ID alone (CD-quality lossless, 16-bit/44.1kHz). Adding Client Secret unlocks Hi-Res up to 24-bit/192kHz.";
const PKCE_NOTE: &str =
    "PKCE — requires both Client ID and Client Secret. Supports Hi-Res up to 24-bit/192kHz.";
const SAFETY_NOTE: &str = "Client ID and Client Secret identify an application, not your personal account. Your TIDAL login is handled separately through TIDAL's standard OAuth 2.0 flow — the same mechanism used by all official TIDAL applications. Credentials are stored locally (encrypted at rest with AES-256-GCM) and only sent to TIDAL's authentication servers.";
const DISCLAIMER: &str = "SONE is an independent, community-driven project. It is not affiliated with, endorsed by, or connected to TIDAL in any way. All content is streamed directly from TIDAL's service and requires a valid paid subscription. SONE is a streaming client only — it does not support offline downloads, and does not redistribute or circumvent protection of any content. All trademarks belong to their respective owners.";

impl Login {
    pub(super) fn render_help(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Modal {
        let heading = |text: &'static str| {
            div()
                .mb_2()
                .font_weight(TypeRole::LabelLarge.weight())
                .text_color(theme.text_primary)
                .child(text)
        };
        let (login, muted) = (cx.entity(), theme.text_muted);
        let close = move |_: &mut Window, cx: &mut App| {
            login.update(cx, |this, cx| {
                this.is_help_open = false;
                cx.notify();
            })
        };
        Modal::new("login-help", close.clone())
            .panel(move |panel| {
                panel
                    .debug_selector(|| "login-help-card".into())
                    .relative()
                    .w_full()
                    .max_w(px(512.))
                    .mx_4()
                    .max_h(relative(0.8))
                    .overflow_y_scroll()
                    .p_6()
                    .text_left()
                    .text_size(px(13.))
                    .line_height(px(21.))
                    .text_color(muted)
            })
            .child(
                div()
                    .absolute()
                    .top_3()
                    .right_3()
                    .child(CloseButton::new("login-help-close", close)),
            )
            .child(
                div()
                    .mb_4()
                    .text_size(px(16.))
                    .font_weight(TypeRole::TitleMedium.emphasized_weight())
                    .text_color(theme.text_primary)
                    .child("What are Client ID and Client Secret?"),
            )
            .children(PARAGRAPHS.map(|text| div().mb_4().child(text)))
            .child(
                div()
                    .mb_4()
                    .child(heading("Do I need both?"))
                    .child(div().mb_2().child("No. There are two login methods:"))
                    .child(div().mb(px(6.)).child(DEVICE_CODE_NOTE))
                    .child(div().child(PKCE_NOTE)),
            )
            .child(
                div()
                    .mb_4()
                    .child(heading("Are my credentials safe?"))
                    .child(SAFETY_NOTE),
            )
            .child(div().h(px(1.)).mb_4().bg(theme.border_subtle))
            .child(
                div()
                    .font_family(MONO)
                    .text_size(px(11.))
                    .line_height(px(18.))
                    .text_color(theme.text_disabled)
                    .child(DISCLAIMER),
            )
    }
}
