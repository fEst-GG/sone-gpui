use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::UserMenu;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::popup_menu::MenuRow;
use crate::settings::AppSettings;
use crate::settings_sheet::controls::{Select, SelectOption, Switch};
use crate::toast::{ToastKind, Toaster};

const DEVICE_INDENT: f32 = 28.;
const SWITCHING_OPACITY: f32 = 0.45;
const PRE_ROLL_SELECT_WIDTH: f32 = 84.;
const PRE_ROLL_CHOICES: [(u32, &str); 7] = [
    (0, "Off"),
    (500, "0.5 s"),
    (1_000, "1 s"),
    (1_500, "1.5 s"),
    (2_000, "2 s"),
    (3_000, "3 s"),
    (5_000, "5 s"),
];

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

    pub(super) fn refresh_output_devices(&mut self, cx: &mut Context<Self>) {
        AppSettings::global(cx).update(cx, |settings, _| settings.forget_output_devices());
        self.is_listing_requested = false;
    }

    pub(super) fn render_output_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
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
        let pre_roll_settings = settings.clone();
        rows.push(
            render_toggle_row(
                "user-menu-bit-perfect",
                "bit-perfect-switch",
                "icons/shield.svg",
                "Bit-perfect",
                current.bit_perfect,
                is_switching,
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
        rows.push(render_pre_roll_row(
            current.dac_pre_roll_millis,
            pre_roll_settings,
            DerivedTheme::global(cx),
        ));
        rows
    }
}

fn render_pre_roll_row(
    pre_roll_millis: u32,
    settings: Entity<AppSettings>,
    theme: &DerivedTheme,
) -> AnyElement {
    let options = PRE_ROLL_CHOICES
        .iter()
        .map(|(millis, label)| SelectOption {
            id: millis.to_string().into(),
            label: (*label).into(),
        })
        .collect();
    div()
        .id("user-menu-pre-roll")
        .debug_selector(|| "user-menu-pre-roll".to_string())
        .w_full()
        .flex()
        .items_center()
        .gap_3()
        .px_4()
        .py(px(10.))
        .text_size(px(14.))
        .line_height(px(21.))
        .font_weight(TypeRole::BodyMedium.weight())
        .child(
            svg()
                .path("icons/clock.svg")
                .size(px(18.))
                .flex_shrink_0()
                .text_color(theme.text_muted),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().text_color(theme.text_secondary).child("DAC pre-roll"))
                .child(
                    div()
                        .text_size(px(11.))
                        .line_height(px(15.))
                        .text_color(theme.text_muted)
                        .child(
                            "Silence before playback after a sample-rate change, \
                             for DACs that cut off the start",
                        ),
                ),
        )
        .child(
            div()
                .w(px(PRE_ROLL_SELECT_WIDTH))
                .flex_shrink_0()
                .child(Select::new(
                    "pre-roll-select",
                    options,
                    Some(pre_roll_millis.to_string().into()),
                    "Off",
                    move |id, _, cx| {
                        let Some((pre_roll_millis, label)) = PRE_ROLL_CHOICES
                            .iter()
                            .find(|(millis, _)| millis.to_string() == id.as_ref())
                        else {
                            return;
                        };
                        settings.update(cx, |settings, cx| {
                            settings.set_dac_pre_roll(*pre_roll_millis, cx)
                        });
                        Toaster::show(
                            format!(
                                "DAC pre-roll {label} — takes effect at the next sample-rate change"
                            ),
                            ToastKind::Info,
                            cx,
                        );
                    },
                )),
        )
        .into_any_element()
}

fn render_toggle_row(
    id: &'static str,
    switch_id: &'static str,
    icon: &'static str,
    label: &'static str,
    is_on: bool,
    is_switching: bool,
) -> MenuRow {
    MenuRow::new(id, label)
        .selector(id)
        .icon(icon)
        .accessory(Switch::new(switch_id, is_on))
        .when(is_switching, |this| this.opacity(SWITCHING_OPACITY))
}

fn format_next_track_notice(name: &str, is_on: bool) -> String {
    let state = if is_on { "on" } else { "off" };
    format!("{name} {state} — takes effect next track")
}
