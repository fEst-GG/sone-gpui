use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sone_net::ProxyType;

use super::{NetworkTab, TEST_FAILURE_FALLBACK};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::signal_path::MONO;

const BANNER_RADIUS: f32 = 11.;
const DOT_SIZE: f32 = 8.;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Banner {
    Idle,
    Pending,
    Success(String),
    Failure(String),
}

impl Banner {
    pub(super) fn from_test(outcome: Result<String, String>) -> Self {
        match outcome {
            Ok(message) if message.is_empty() => Self::Success("Connected".to_string()),
            Ok(message) => Self::Success(message),
            Err(message) if message.trim().is_empty() => {
                Self::Failure(TEST_FAILURE_FALLBACK.to_string())
            }
            Err(message) => Self::Failure(message),
        }
    }

    pub(super) fn is_failure(&self) -> bool {
        matches!(self, Self::Failure(_))
    }

    pub(super) fn message(&self) -> &str {
        match self {
            Self::Idle => "Not tested",
            Self::Pending => "Testing…",
            Self::Success(message) | Self::Failure(message) => message,
        }
    }
}

impl NetworkTab {
    pub(super) fn resolve_banner(&self, cx: &App) -> Banner {
        if self.banner != Banner::Idle {
            return self.banner.clone();
        }
        match self.settings.read(cx).proxy_error() {
            Some(error) if self.hidden_error.as_deref() != Some(error) => {
                Banner::Failure(error.to_string())
            }
            _ => Banner::Idle,
        }
    }

    pub(super) fn render_banner(&self, banner: &Banner, theme: &DerivedTheme) -> Div {
        let (surface, border, tone) = match banner {
            Banner::Success(_) => (
                theme.accent.alpha(0.1),
                theme.accent.alpha(0.2),
                theme.accent,
            ),
            Banner::Failure(_) => (theme.error.alpha(0.1), theme.error.alpha(0.25), theme.error),
            Banner::Idle | Banner::Pending => {
                (theme.bg_inset, theme.border_subtle, theme.text_muted)
            }
        };
        let dot = match banner {
            Banner::Success(_) => theme.accent,
            Banner::Failure(_) => theme.error,
            Banner::Idle | Banner::Pending => theme.text_faint,
        };
        let glow = matches!(banner, Banner::Success(_) | Banner::Failure(_)).then(|| {
            vec![BoxShadow {
                color: dot.alpha(0.2).into(),
                offset: point(px(0.), px(0.)),
                blur_radius: px(0.),
                spread_radius: px(3.),
                inset: false,
            }]
        });
        let endpoint = format!(
            "{}://{}:{}",
            format_scheme(&self.proxy.proxy_type),
            use_placeholder(&self.proxy.host, "host"),
            match self.proxy.port {
                0 => "port".to_string(),
                port => port.to_string(),
            },
        );
        div()
            .debug_selector(|| "proxy-banner".into())
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(10.))
            .px(px(13.))
            .py(px(11.))
            .rounded(px(BANNER_RADIUS))
            .border_1()
            .border_color(border)
            .bg(surface)
            .when(self.proxy.enabled, |this| this.mb_4())
            .child(
                div()
                    .size(px(DOT_SIZE))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(dot)
                    .when_some(glow, |this, glow| this.shadow(glow)),
            )
            .when(self.proxy.enabled, |this| {
                this.child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .font_family(MONO)
                        .text_size(px(12.))
                        .text_color(theme.text_secondary)
                        .child(endpoint),
                )
            })
            .child(
                div()
                    .debug_selector(|| "proxy-banner-message".into())
                    .ml_auto()
                    .min_w_0()
                    .text_size(px(11.))
                    .font_weight(TypeRole::LabelLarge.emphasized_weight())
                    .text_color(tone)
                    .child(banner.message().to_string()),
            )
    }
}

pub(super) fn format_scheme(proxy_type: &ProxyType) -> &'static str {
    match proxy_type {
        ProxyType::Http => "http",
        ProxyType::Socks5 => "socks5",
    }
}

fn use_placeholder<'a>(value: &'a str, placeholder: &'a str) -> &'a str {
    match value {
        "" => placeholder,
        value => value,
    }
}
