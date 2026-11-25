mod notice;
#[cfg(test)]
mod tests;

use std::time::Duration;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sone_net::proxy::ProxyStatus;

use crate::appearance::{DerivedTheme, TypeRole};
use crate::settings::AppSettings;
use crate::settings_sheet::controls::{is_ring_visible, render_focus_ring, use_focus_handle};
use notice::{describe, Notice};

const POLL_INTERVAL: Duration = Duration::from_secs(15);

pub struct NetworkSettingsRequested;

pub struct ProxyNotice {
    status: ProxyStatus,
    settings: Option<Entity<AppSettings>>,
    offers_settings: bool,
    dismissed_key: Option<String>,
    is_turning_off: bool,
    _turn_off_task: Option<Task<()>>,
    _settings_subscription: Option<Subscription>,
    _poll_task: Task<()>,
}

impl EventEmitter<NetworkSettingsRequested> for ProxyNotice {}

impl ProxyNotice {
    pub fn new(offers_settings: bool, cx: &mut Context<Self>) -> Self {
        let settings = AppSettings::try_global(cx);
        let status = settings.as_ref().map_or(ProxyStatus::Off, |settings| {
            settings.read(cx).proxy_status(cx)
        });
        let settings_subscription = settings
            .as_ref()
            .map(|settings| cx.observe(settings, |this, _, cx| this.refresh(cx)));
        let poll_task = cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(POLL_INTERVAL).await;
            let Ok(probe_task) = this.update(cx, |this, cx| this.start_probe(cx)) else {
                return;
            };
            if let Some(task) = probe_task {
                task.await;
            }
            if this.update(cx, |this, cx| this.refresh(cx)).is_err() {
                return;
            }
        });
        Self {
            status,
            settings,
            offers_settings,
            dismissed_key: None,
            is_turning_off: false,
            _turn_off_task: None,
            _settings_subscription: settings_subscription,
            _poll_task: poll_task,
        }
    }

    pub fn set_offers_settings(&mut self, offers_settings: bool, cx: &mut Context<Self>) {
        if self.offers_settings != offers_settings {
            self.offers_settings = offers_settings;
            self.dismissed_key = None;
            cx.notify();
        }
    }

    fn start_probe(&self, cx: &mut Context<Self>) -> Option<Task<()>> {
        let is_unreachable = matches!(self.status, ProxyStatus::Unreachable { .. });
        let settings = self.settings.as_ref().filter(|_| is_unreachable)?;
        Some(settings.read(cx).probe_proxy_reachability(cx))
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(settings) = &self.settings else {
            return;
        };
        let status = settings.read(cx).proxy_status(cx);
        if status == self.status {
            return;
        }
        self.status = status;
        let key = describe(&self.status).map(|notice| notice.key);
        if self.dismissed_key != key {
            self.dismissed_key = None;
        }
        cx.notify();
    }

    fn turn_off(&mut self, cx: &mut Context<Self>) {
        let Some(settings) = self.settings.clone() else {
            return;
        };
        self.is_turning_off = true;
        let task = settings.update(cx, |settings, cx| settings.turn_off_proxy(cx));
        self._turn_off_task = Some(cx.spawn(async move |this, cx| {
            task.await;
            this.update(cx, |this, cx| {
                this.is_turning_off = false;
                this.refresh(cx);
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn dismiss(&mut self, cx: &mut Context<Self>) {
        self.dismissed_key = describe(&self.status).map(|notice| notice.key);
        cx.notify();
    }
}

fn render_button(
    id: &'static str,
    label: &'static str,
    accent: Rgba,
    is_disabled: bool,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let theme = *DerivedTheme::global(cx);
    let focus_handle = use_focus_handle(id, "focus", window, cx);
    let is_ringed = is_ring_visible(&focus_handle, window);
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .relative()
        .px(px(10.))
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(accent.alpha(0.4))
        .text_size(px(11.5))
        .font_weight(TypeRole::LabelLarge.emphasized_weight())
        .text_color(theme.text_primary)
        .track_focus(&focus_handle)
        .when(is_disabled, |this| this.opacity(0.5))
        .when(!is_disabled, |this| {
            this.cursor_pointer()
                .hover(move |style| style.bg(accent.alpha(0.15)))
        })
        .children(is_ringed.then(|| render_focus_ring(0., 6., &theme)))
        .child(label)
}

impl Render for ProxyNotice {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(Notice {
            tone,
            headline,
            detail,
            key,
        }) = describe(&self.status)
        else {
            return div().into_any_element();
        };
        if self.dismissed_key.as_ref() == Some(&key) {
            return div().into_any_element();
        }
        let theme = *DerivedTheme::global(cx);
        let accent = tone.accent();
        let turn_off_label = match self.is_turning_off {
            true => "Turning off…",
            false => "Turn off proxy",
        };
        let settings_button = self.offers_settings.then(|| {
            render_button(
                "proxy-notice-settings",
                "Open network settings",
                accent,
                false,
                window,
                cx,
            )
            .on_click(cx.listener(|_, _, _, cx| cx.emit(NetworkSettingsRequested)))
        });
        let turn_off_button = render_button(
            "proxy-notice-turn-off",
            turn_off_label,
            accent,
            self.is_turning_off,
            window,
            cx,
        )
        .when(!self.is_turning_off, |this| {
            this.on_click(cx.listener(|this, _, _, cx| this.turn_off(cx)))
        });
        let dismiss_button = self.offers_settings.then(|| {
            render_button("proxy-notice-dismiss", "×", accent, false, window, cx)
                .tooltip(move |window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(tone.dismiss_hint())
                        .build(window, cx)
                })
                .on_click(cx.listener(|this, _, _, cx| this.dismiss(cx)))
        });
        let text = |content: String, color: Rgba| {
            div()
                .min_w_0()
                .text_size(px(11.5))
                .text_color(color)
                .child(content)
        };
        div()
            .id("proxy-notice")
            .debug_selector(|| "proxy-notice".into())
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(10.))
            .px_4()
            .py(px(10.))
            .border_b_1()
            .border_color(accent.alpha(0.25))
            .bg(accent.alpha(0.1))
            .child(div().size_2().flex_shrink_0().rounded_full().bg(accent))
            .child(text(headline, accent).font_weight(TypeRole::LabelLarge.emphasized_weight()))
            .child(text(detail, theme.text_muted))
            .child(
                div()
                    .ml_auto()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap_2()
                    .children(settings_button)
                    .child(turn_off_button)
                    .children(dismiss_button),
            )
            .into_any_element()
    }
}
