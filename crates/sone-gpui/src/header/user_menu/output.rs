use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::UserMenu;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::settings::AppSettings;
use crate::settings_sheet::controls::{Select, SelectOption, Switch};
use crate::toast::{ToastKind, Toaster};

const DEVICE_INDENT: f32 = 28.;
const SWITCHING_OPACITY: f32 = 0.45;

impl UserMenu {
    pub(super) fn sync_output(&mut self, cx: &mut Context<Self>) {
        let settings = AppSettings::global(cx);
        if self._settings_subscription.is_none() {
            self._settings_subscription = Some(cx.observe(&settings, |_, _, cx| cx.notify()));
        }
        if !settings.read(cx).get().exclusive_mode {
            self.is_listing_requested = false;
            self._listing_task = None;
            self.devices.clear();
            return;
        }
        if self.is_listing_requested {
            return;
        }
        self.is_listing_requested = true;
        let listing = settings.update(cx, |settings, cx| settings.list_output_devices(cx));
        self._listing_task = Some(cx.spawn(async move |this, cx| {
            let Ok(devices) = listing.await else {
                return;
            };
            this.update(cx, |this, cx| {
                this.devices = devices;
                cx.notify();
            })
            .ok();
        }));
    }

    pub(super) fn render_output_rows(
        &self,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let settings = AppSettings::global(cx);
        let current = settings.read(cx).get().clone();
        let is_switching = settings.read(cx).is_output_switching();
        let exclusive_settings = settings.clone();
        let mut rows = vec![render_toggle_row(
            "user-menu-exclusive",
            "exclusive-switch",
            "icons/headphones.svg",
            "Exclusive output",
            current.exclusive_mode,
            is_switching,
            theme,
        )
        .on_click(move |_, _, cx| {
            if exclusive_settings.read(cx).is_output_switching() {
                return;
            }
            let is_enabled = !exclusive_settings.read(cx).get().exclusive_mode;
            exclusive_settings.update(cx, |settings, cx| {
                settings.set_exclusive_mode(is_enabled, cx)
            });
            Toaster::show(
                format_next_track_notice("Exclusive output", is_enabled),
                ToastKind::Info,
                cx,
            );
        })
        .into_any_element()];
        if !current.exclusive_mode {
            return rows;
        }
        if !self.devices.is_empty() {
            let device_settings = settings.clone();
            rows.push(
                div()
                    .px_4()
                    .py_1()
                    .relative()
                    .child(
                        div().ml(px(DEVICE_INDENT)).child(Select::new(
                            "device-select",
                            self.devices
                                .iter()
                                .map(|device| SelectOption {
                                    id: device.id.clone().into(),
                                    label: device.name.clone().into(),
                                })
                                .collect(),
                            current.exclusive_device.map(Into::into),
                            "Select device",
                            move |id, _, cx| {
                                device_settings.update(cx, |settings, cx| {
                                    settings.set_exclusive_device(id, cx)
                                })
                            },
                        )),
                    )
                    .into_any_element(),
            );
        }
        rows.push(
            render_toggle_row(
                "user-menu-bit-perfect",
                "bit-perfect-switch",
                "icons/shield.svg",
                "Bit-perfect",
                current.bit_perfect,
                is_switching,
                theme,
            )
            .on_click(move |_, _, cx| {
                if settings.read(cx).is_output_switching() {
                    return;
                }
                let is_enabled = !settings.read(cx).get().bit_perfect;
                settings.update(cx, |settings, cx| settings.set_bit_perfect(is_enabled, cx));
                Toaster::show(
                    format_next_track_notice("Bit-perfect", is_enabled),
                    ToastKind::Info,
                    cx,
                );
            })
            .into_any_element(),
        );
        rows
    }
}

fn render_toggle_row(
    id: &'static str,
    switch_id: &'static str,
    icon: &'static str,
    label: &'static str,
    is_on: bool,
    is_switching: bool,
    theme: &DerivedTheme,
) -> Stateful<Div> {
    let hover = (theme.text_primary, theme.border_subtle);
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .w_full()
        .flex()
        .items_center()
        .gap_3()
        .px_4()
        .py(px(10.))
        .text_size(px(13.))
        .font_weight(TypeRole::BodyMedium.weight())
        .text_color(theme.text_secondary)
        .cursor_pointer()
        .hover(move |style| style.text_color(hover.0).bg(hover.1))
        .when(is_switching, |this| this.opacity(SWITCHING_OPACITY))
        .child(
            svg()
                .path(icon)
                .size(px(16.))
                .text_color(theme.text_secondary),
        )
        .child(div().flex_1().child(label))
        .child(Switch::new(switch_id, is_on))
}

fn format_next_track_notice(name: &str, is_on: bool) -> String {
    let state = if is_on { "on" } else { "off" };
    format!("{name} {state} — takes effect next track")
}
