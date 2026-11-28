mod banner;
mod fields;
mod parts;
pub(super) use parts::render_label;
#[cfg(test)]
mod tests;

use std::time::Duration;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use sone_net::{ProxySettings, ProxyType};

use super::controls::{render_section_header, SettingRow, Switch};
use crate::appearance::DerivedTheme;
use crate::settings::{is_proxy_submittable, AppSettings};
use banner::Banner;
use fields::{Field, Fields};

const SAVE_DELAY: Duration = Duration::from_millis(500);
const TEST_FAILURE_FALLBACK: &str = "Connection failed — check host, port, and credentials";

pub struct NetworkTab {
    settings: Entity<AppSettings>,
    proxy: ProxySettings,
    fields: Option<Fields>,
    banner: Banner,
    hidden_error: Option<String>,
    save_task: Option<Task<()>>,
    test_task: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl NetworkTab {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let settings = AppSettings::global(cx);
        let subscription = cx.observe(&settings, |_, _, cx| cx.notify());
        let release = cx.on_release(|this, cx| this.flush_pending_save(cx));
        Self {
            proxy: settings.read(cx).get().proxy.clone(),
            settings,
            fields: None,
            banner: Banner::Idle,
            hidden_error: None,
            save_task: None,
            test_task: None,
            _subscriptions: vec![subscription, release],
        }
    }

    fn open_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Fields {
        if let Some(fields) = &self.fields {
            return fields.clone();
        }
        let fields = Fields::new(&self.proxy, window, cx);
        for (field, input) in fields.inputs() {
            let subscription = cx.subscribe_in(
                &input,
                window,
                move |this, input, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.read_field(field, input, window, cx);
                    }
                },
            );
            self._subscriptions.push(subscription);
        }
        self.fields = Some(fields.clone());
        fields
    }

    fn read_field(
        &mut self,
        field: Field,
        input: &Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = input.read(cx).value().to_string();
        let is_changed = match field {
            Field::Host => assign_if_changed(&mut self.proxy.host, text),
            Field::Port => {
                let port = Field::parse_port(&text, self.proxy.port);
                let shown = Field::format_port(port);
                if shown != text {
                    input.update(cx, |input, cx| input.set_value(shown, window, cx));
                }
                assign_if_changed(&mut self.proxy.port, port)
            }
            Field::Username => assign_if_changed(&mut self.proxy.username, wrap_non_empty(text)),
            Field::Password => assign_if_changed(&mut self.proxy.password, wrap_non_empty(text)),
        };
        if is_changed {
            self.mark_edited(cx);
        }
    }

    fn toggle_enabled(&mut self, cx: &mut Context<Self>) {
        self.proxy.enabled = !self.proxy.enabled;
        self.mark_edited(cx);
    }

    fn toggle_protocol(&mut self, cx: &mut Context<Self>) {
        self.proxy.proxy_type = match self.proxy.proxy_type {
            ProxyType::Http => ProxyType::Socks5,
            ProxyType::Socks5 => ProxyType::Http,
        };
        self.mark_edited(cx);
    }

    fn mark_edited(&mut self, cx: &mut Context<Self>) {
        self.banner = Banner::Idle;
        self.test_task = None;
        self.hidden_error = self.settings.read(cx).proxy_error().map(String::from);
        self.save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            this.update(cx, |this, cx| this.submit(cx)).ok();
        }));
        cx.notify();
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        self.save_task = None;
        if !is_proxy_submittable(&self.proxy) {
            return;
        }
        self.hidden_error = None;
        let proxy = self.proxy.clone();
        self.settings
            .update(cx, |settings, cx| settings.set_proxy(proxy, cx));
    }

    fn flush_pending_save(&mut self, cx: &mut App) {
        if self.save_task.is_none() || !is_proxy_submittable(&self.proxy) {
            return;
        }
        let proxy = self.proxy.clone();
        self.settings
            .update(cx, |settings, cx| settings.set_proxy(proxy, cx));
    }

    fn test_connection(&mut self, cx: &mut Context<Self>) {
        self.banner = Banner::Pending;
        let outcome = self.settings.read(cx).test_proxy(self.proxy.clone(), cx);
        self.test_task = Some(cx.spawn(async move |this, cx| {
            let outcome = outcome.await;
            this.update(cx, |this, cx| {
                this.test_task = None;
                this.banner = Banner::from_test(outcome);
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }
}

fn assign_if_changed<T: PartialEq>(slot: &mut T, value: T) -> bool {
    if *slot == value {
        return false;
    }
    *slot = value;
    true
}

fn wrap_non_empty(text: String) -> Option<String> {
    (!text.is_empty()).then_some(text)
}

impl Render for NetworkTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let tab = cx.entity();
        let banner = self.resolve_banner(cx);
        let configuration = (self.proxy.enabled || banner.is_failure())
            .then(|| self.render_configuration(&banner, window, &theme, cx));
        div()
            .child(render_section_header("Network", true, &theme))
            .child(
                SettingRow::new("proxy", "Proxy")
                    .subtitle("Route all Tidal traffic through a proxy server")
                    .control(
                        Switch::new("proxy-switch", self.proxy.enabled).on_toggle(move |_, cx| {
                            tab.update(cx, |tab, cx| tab.toggle_enabled(cx))
                        }),
                    ),
            )
            .children(configuration)
    }
}
