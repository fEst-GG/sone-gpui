use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::TidalDevice;

use super::switch::has_downloads;
use super::{DeviceList, OfflineDevice, NO_REGISTRATION_VARIABLE};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::settings_sheet::controls::{
    render_section_header, ActionButton, ButtonKind, SettingGroup, SettingRow, Switch,
};

const SIGN_IN_REFUSAL: i64 = 6002;
const LIMIT_NOTE: &str = "TIDAL allows five devices to download for offline use.";

#[derive(IntoElement)]
pub struct DeviceSection {
    device: Entity<OfflineDevice>,
}

impl DeviceSection {
    pub fn new(device: Entity<OfflineDevice>) -> Self {
        Self { device }
    }
}

fn describe_status(
    device: &OfflineDevice,
    this_device: Option<&TidalDevice>,
    has_downloads: bool,
) -> String {
    let authorized_date = this_device
        .filter(|own_device| own_device.is_authorized_for_offline)
        .map(|own_device| format_date(own_device.authorized_for_offline_date.as_deref()));
    match authorized_date {
        _ if device.is_blocked() => format!("Turned off by {NO_REGISTRATION_VARIABLE}=1"),
        Some(date) => format!("Authorized for offline use{date}"),
        None if !device.is_enabled() => "Off. Downloads still play on this computer.".into(),
        None if device.is_registering() => "Authorizing…".into(),
        None if device.refusal().is_some_and(|refusal| refusal.is_limit) => {
            "Not authorized: TIDAL's device limit is reached".into()
        }
        None if device.is_refused() => {
            match device.refusal().and_then(|refusal| refusal.sub_status) {
                Some(SIGN_IN_REFUSAL) => {
                    format!("Not authorized: this sign-in can't register devices with TIDAL ({SIGN_IN_REFUSAL})")
                }
                Some(sub_status) => {
                    format!("Not authorized: TIDAL refused this computer ({sub_status})")
                }
                None => "Not authorized: TIDAL refused this computer".into(),
            }
        }
        None if has_downloads => "Not authorized yet. The next download tries again.".into(),
        None => "Authorizes with the first download".into(),
    }
}

fn format_date(date: Option<&str>) -> String {
    date.and_then(|date| date.get(..10))
        .map(|day| format!(" since {day}"))
        .unwrap_or_default()
}

fn render_device_row(
    device: &Entity<OfflineDevice>,
    target: TidalDevice,
    is_this_device: bool,
    theme: &DerivedTheme,
) -> Div {
    let id = target.id;
    let date = format_date(target.authorized_for_offline_date.as_deref());
    let device = device.clone();
    let hover_text = theme.text_primary;
    let hover_border = theme.accent.alpha(0.5);
    div()
        .debug_selector(move || format!("offline-device-row-{id}"))
        .flex()
        .items_center()
        .gap(px(14.))
        .px_4()
        .py_3()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_size(px(13.5))
                        .font_weight(TypeRole::TitleMedium.weight())
                        .text_color(theme.text_primary)
                        .child(div().min_w_0().truncate().child(target.name.clone()))
                        .when(is_this_device, |this| {
                            this.child(
                                div()
                                    .debug_selector(|| "offline-device-this".into())
                                    .flex_none()
                                    .px_2()
                                    .rounded_full()
                                    .bg(theme.hl_med)
                                    .text_size(px(11.))
                                    .text_color(theme.text_secondary)
                                    .child("This computer"),
                            )
                        }),
                )
                .child(
                    div()
                        .mt(px(2.))
                        .text_size(px(11.5))
                        .text_color(theme.text_muted)
                        .child(format!("Authorized{date}")),
                ),
        )
        .child(
            div()
                .id(("offline-device-deauthorize", id))
                .debug_selector(move || format!("offline-device-deauthorize-{id}"))
                .px_3()
                .py_1()
                .rounded_md()
                .border_1()
                .border_color(theme.border_subtle)
                .cursor_pointer()
                .text_size(px(12.))
                .font_weight(TypeRole::LabelLarge.weight())
                .text_color(theme.text_secondary)
                .hover(move |style| style.text_color(hover_text).border_color(hover_border))
                .child("Deauthorize")
                .on_click(move |_, _, cx| {
                    let target = target.clone();
                    device.update(cx, |device, cx| device.ask_deauthorization(target, cx));
                }),
        )
}

fn render_note(selector: &'static str, text: &'static str, theme: &DerivedTheme) -> Div {
    div()
        .debug_selector(move || selector.into())
        .px_4()
        .py_3()
        .text_size(px(12.))
        .text_color(theme.text_muted)
        .child(text)
}

impl RenderOnce for DeviceSection {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let state = self.device.read(cx);
        let this_device = state.this_device(cx);
        let status = describe_status(state, this_device.as_ref(), has_downloads(cx));
        let (is_on, is_blocked) = (state.is_enabled(), state.is_blocked());
        let device_list = state.device_list().cloned();
        let (switch_device, list_device) = (self.device.clone(), self.device.clone());
        let mut group = SettingGroup::new()
            .child(
                SettingRow::new("offline-device", "Use this computer for offline")
                    .subtitle(status)
                    .control(
                        Switch::new("offline-device-switch", is_on)
                            .disabled(is_blocked)
                            .on_toggle(move |_, cx| {
                                switch_device.update(cx, |device, cx| {
                                    device.set_enabled(!device.is_enabled(), cx)
                                })
                            }),
                    ),
            )
            .child(
                SettingRow::new("offline-devices", "Authorized devices")
                    .subtitle(LIMIT_NOTE)
                    .control(
                        ActionButton::new(
                            "offline-devices-manage",
                            if device_list.is_some() {
                                "Hide devices"
                            } else {
                                "Manage devices"
                            },
                            ButtonKind::Outlined,
                            Rc::new(move |_, cx| {
                                list_device.update(cx, |device, cx| device.toggle_device_list(cx))
                            }),
                        )
                        .compact(),
                    ),
            );
        match device_list {
            None => {}
            Some(DeviceList::Pending) => {
                group = group.child(render_note(
                    "offline-devices-loading",
                    "Loading devices…",
                    &theme,
                ))
            }
            Some(DeviceList::Unavailable) => {
                group = group.child(render_note(
                    "offline-devices-failed",
                    "The devices could not be loaded.",
                    &theme,
                ))
            }
            Some(DeviceList::Ready(devices)) if devices.is_empty() => {
                group = group.child(render_note(
                    "offline-devices-empty",
                    "No devices are authorized.",
                    &theme,
                ))
            }
            Some(DeviceList::Ready(devices)) => {
                let this_device_id = this_device.map(|own_device| own_device.id);
                for target in devices {
                    let is_this_device = this_device_id == Some(target.id);
                    group = group.child(render_device_row(
                        &self.device,
                        target,
                        is_this_device,
                        &theme,
                    ));
                }
            }
        }
        div()
            .child(render_section_header("Offline", false, &theme))
            .child(group)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    use tidal_client::tidal_api::TidalDevice;

    use super::describe_status;
    use crate::offline_device::{OfflineDevice, Refusal};

    fn make_device(is_enabled: bool, is_blocked: bool, refusal: Option<Refusal>) -> OfflineDevice {
        OfflineDevice {
            is_enabled,
            is_blocked,
            is_registering: false,
            refusal,
            device_list: None,
            list_generation: 0,
            session_generation: 0,
            prompt: None,
            registration_lock: Arc::default(),
            stored_preference: Arc::new(AtomicBool::new(is_enabled)),
        }
    }

    #[test]
    fn the_status_line_follows_the_device_and_the_downloads() {
        let authorized_device = TidalDevice {
            id: 501,
            name: "SONE on desk".into(),
            is_authorized_for_offline: true,
            authorized_for_offline_date: Some("2026-11-28T10:00:00.000+0000".into()),
        };
        let cases = [
            (
                make_device(true, true, None),
                Some(&authorized_device),
                false,
                "Turned off by SONE_NO_OFFLINE_REGISTRATION=1",
            ),
            (
                make_device(true, false, None),
                Some(&authorized_device),
                true,
                "Authorized for offline use since 2026-11-28",
            ),
            (
                make_device(false, false, None),
                None,
                true,
                "Off. Downloads still play on this computer.",
            ),
            (
                make_device(
                    true,
                    false,
                    Some(Refusal {
                        sub_status: Some(6002),
                        is_limit: true,
                    }),
                ),
                None,
                true,
                "Not authorized: TIDAL's device limit is reached",
            ),
            (
                make_device(
                    true,
                    false,
                    Some(Refusal {
                        sub_status: Some(6002),
                        is_limit: false,
                    }),
                ),
                None,
                true,
                "Not authorized: this sign-in can't register devices with TIDAL (6002)",
            ),
            (
                make_device(
                    true,
                    false,
                    Some(Refusal {
                        sub_status: Some(1234),
                        is_limit: false,
                    }),
                ),
                None,
                true,
                "Not authorized: TIDAL refused this computer (1234)",
            ),
            (
                make_device(
                    true,
                    false,
                    Some(Refusal {
                        sub_status: None,
                        is_limit: false,
                    }),
                ),
                None,
                true,
                "Not authorized: TIDAL refused this computer",
            ),
            (
                make_device(true, false, None),
                None,
                true,
                "Not authorized yet. The next download tries again.",
            ),
            (
                make_device(true, false, None),
                None,
                false,
                "Authorizes with the first download",
            ),
        ];
        for (device, this_device, has_downloads, expected_status) in cases {
            assert_eq!(
                describe_status(&device, this_device, has_downloads),
                expected_status
            );
        }
    }
}
