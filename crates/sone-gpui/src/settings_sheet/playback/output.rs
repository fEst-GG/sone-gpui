use gpui_kit::*;

use super::rows::SWITCHING;
use super::{DeviceListing, PlaybackTab};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::settings_sheet::controls::{Select, SelectOption, SettingGroup, SettingRow, Switch};
use crate::toast::{ToastKind, Toaster};

impl PlaybackTab {
    pub(super) fn render_output_group(
        &self,
        _tab: &Entity<Self>,
        cx: &mut Context<Self>,
    ) -> SettingGroup {
        let theme = *DerivedTheme::global(cx);
        let settings = self.settings.read(cx);
        let (is_exclusive, is_bit_perfect, device) = (
            settings.get().exclusive_mode,
            settings.get().bit_perfect,
            settings.get().exclusive_device.clone(),
        );
        let reason = settings
            .is_output_switching()
            .then(|| SharedString::from(SWITCHING));
        let exclusive_settings = self.settings.clone();
        let bit_perfect_settings = self.settings.clone();
        let device_settings = self.settings.clone();
        let mut group = SettingGroup::new().child(
            SettingRow::new("exclusive", "Exclusive output")
                .disabled(reason.clone())
                .control(
                    Switch::new("exclusive-switch", is_exclusive)
                        .disabled(reason.is_some())
                        .on_toggle(move |_, cx| {
                            let next = !exclusive_settings.read(cx).get().exclusive_mode;
                            exclusive_settings
                                .update(cx, |settings, cx| settings.set_exclusive_mode(next, cx));
                            Toaster::show(
                                format_next_track_notice("Exclusive output", next),
                                ToastKind::Info,
                                cx,
                            );
                        }),
                ),
        );
        if !is_exclusive {
            return group;
        }
        group = group.child(self.render_devices(device, device_settings, &theme));
        group.child(
            SettingRow::new("bit-perfect", "Bit-perfect")
                .disabled(reason.clone())
                .control(
                    Switch::new("bit-perfect-switch", is_bit_perfect)
                        .disabled(reason.is_some())
                        .on_toggle(move |_, cx| {
                            let next = !bit_perfect_settings.read(cx).get().bit_perfect;
                            bit_perfect_settings
                                .update(cx, |settings, cx| settings.set_bit_perfect(next, cx));
                            Toaster::show(
                                format_next_track_notice("Bit-perfect", next),
                                ToastKind::Info,
                                cx,
                            );
                        }),
                ),
        )
    }

    fn render_devices(
        &self,
        device: Option<String>,
        settings: Entity<crate::settings::AppSettings>,
        theme: &DerivedTheme,
    ) -> Div {
        let note = |text: String| {
            div()
                .debug_selector(|| "device-note".into())
                .flex()
                .items_center()
                .gap_2()
                .text_size(px(11.5))
                .font_weight(TypeRole::BodyMedium.weight())
                .text_color(theme.text_muted)
                .child(text)
        };
        let content = match &self.devices {
            DeviceListing::NotRequested | DeviceListing::Loading => {
                note("Loading output devices…".into()).into_any_element()
            }
            DeviceListing::Failed(message) => {
                note(format!("The output devices could not be listed: {message}"))
                    .into_any_element()
            }
            DeviceListing::Ready(devices) if devices.is_empty() => {
                note("No output devices found".into()).into_any_element()
            }
            DeviceListing::Ready(devices) => Select::new(
                "device-select",
                devices
                    .iter()
                    .map(|device| SelectOption {
                        id: device.id.clone().into(),
                        label: device.name.clone().into(),
                    })
                    .collect(),
                device.map(Into::into),
                "Select device",
                move |id, _, cx| {
                    settings.update(cx, |settings, cx| settings.set_exclusive_device(id, cx))
                },
            )
            .into_any_element(),
        };
        div().px_4().pb_3().child(content)
    }
}

fn format_next_track_notice(name: &str, is_on: bool) -> String {
    let state = if is_on { "on" } else { "off" };
    format!("{name} {state} — takes effect next track")
}
