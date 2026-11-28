mod parts;
#[cfg(test)]
mod tests;
mod validate;

use std::time::Duration;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;

use super::controls::{render_section_header, SettingRow, Switch};
use crate::appearance::DerivedTheme;
use crate::overlay::Overlay;
use crate::settings::AppSettings;
use validate::{check_host, check_port};

const COPIED_DURATION: Duration = Duration::from_millis(1500);

#[derive(Clone, Copy, PartialEq)]
enum Field {
    Host,
    Port,
}

pub struct OverlayTab {
    settings: Entity<AppSettings>,
    overlay: Entity<Overlay>,
    host: Option<Entity<InputState>>,
    port: Option<Entity<InputState>>,
    host_error: Option<&'static str>,
    port_error: Option<&'static str>,
    is_copied: bool,
    _copy_task: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl OverlayTab {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let settings = AppSettings::global(cx);
        let overlay = Overlay::global(cx);
        let subscriptions = vec![
            cx.observe(&settings, |_, _, cx| cx.notify()),
            cx.observe(&overlay, |_, _, cx| cx.notify()),
        ];
        Self {
            settings,
            overlay,
            host: None,
            port: None,
            host_error: None,
            port_error: None,
            is_copied: false,
            _copy_task: None,
            _subscriptions: subscriptions,
        }
    }

    fn open_inputs(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<InputState>, Entity<InputState>) {
        if let (Some(host), Some(port)) = (&self.host, &self.port) {
            return (host.clone(), port.clone());
        }
        let stored = self.settings.read(cx).get();
        let (host_text, port_text) = (stored.overlay_host.clone(), stored.overlay_port.to_string());
        let host = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("127.0.0.1")
                .default_value(host_text)
        });
        let port = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("5578")
                .default_value(port_text)
        });
        for (field, input) in [(Field::Host, &host), (Field::Port, &port)] {
            let subscription = cx.subscribe(input, move |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.apply(field, cx);
                }
            });
            self._subscriptions.push(subscription);
        }
        self.host = Some(host.clone());
        self.port = Some(port.clone());
        (host, port)
    }

    fn apply(&mut self, field: Field, cx: &mut Context<Self>) {
        let settings = self.settings.clone();
        match field {
            Field::Host => {
                let Some(input) = self.host.clone() else {
                    return;
                };
                let text = input.read(cx).value();
                self.host_error = check_host(&text).err();
                if let Ok(host) = check_host(&text) {
                    settings.update(cx, |settings, cx| settings.set_overlay_host(&host, cx));
                }
            }
            Field::Port => {
                let Some(input) = self.port.clone() else {
                    return;
                };
                let text = input.read(cx).value();
                self.port_error = check_port(&text).err();
                if let Ok(port) = check_port(&text) {
                    settings.update(cx, |settings, cx| settings.set_overlay_port(port, cx));
                }
            }
        }
        cx.notify();
    }

    fn copy_url(&mut self, url: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(url));
        self.is_copied = true;
        self._copy_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED_DURATION).await;
            this.update(cx, |this, cx| {
                this.is_copied = false;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }
}

impl Render for OverlayTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let (host, port) = self.open_inputs(window, cx);
        let is_enabled = self.settings.read(cx).get().overlay_enabled;
        let settings = self.settings.clone();
        div()
            .child(render_section_header("OBS Overlay", true, &theme))
            .child(
                SettingRow::new("overlay", "Browser source overlay")
                    .subtitle("Expose a local page for OBS/Streamlabs — add it as a Browser Source")
                    .control(
                        Switch::new("overlay-switch", is_enabled).on_toggle(move |_, cx| {
                            settings.update(cx, |settings, cx| {
                                settings.set_overlay_enabled(!settings.get().overlay_enabled, cx)
                            })
                        }),
                    ),
            )
            .child(self.render_panel(&host, &port, is_enabled, &theme, cx))
    }
}
