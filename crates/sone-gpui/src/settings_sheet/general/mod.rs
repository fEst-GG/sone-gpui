#[cfg(test)]
mod tests;

use gpui_kit::*;

use super::controls::{
    render_section_header, Choice, ChoiceList, ChoiceStyle, SettingGroup, SettingRow, Switch,
};
use crate::appearance::DerivedTheme;
use crate::main_window::MainWindow;
use crate::offline_device::{DeviceSection, OfflineDevice};
use crate::settings::AppSettings;
use crate::window_chrome::TitleBarMode;

static MODES: [Choice; 3] = [
    Choice {
        key: "title-bar-system",
        id: "system",
        label: "System",
        spec: "Native OS title bar and window controls.",
    },
    Choice {
        key: "title-bar-custom",
        id: "custom",
        label: "Custom",
        spec: "SONE's own in-app title bar, themed to match.",
    },
    Choice {
        key: "title-bar-hidden",
        id: "hidden",
        label: "Hidden",
        spec: "Frameless — no title bar at all.",
    },
];

fn format_mode_id(mode: TitleBarMode) -> &'static str {
    match mode {
        TitleBarMode::Native => "system",
        TitleBarMode::Custom => "custom",
        TitleBarMode::Hidden => "hidden",
    }
}

fn parse_mode(id: &str) -> Option<TitleBarMode> {
    match id {
        "system" => Some(TitleBarMode::Native),
        "custom" => Some(TitleBarMode::Custom),
        "hidden" => Some(TitleBarMode::Hidden),
        _ => None,
    }
}

pub struct GeneralTab {
    settings: Entity<AppSettings>,
    offline_device: Option<Entity<OfflineDevice>>,
    _subscriptions: Vec<Subscription>,
}

impl GeneralTab {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let settings = AppSettings::global(cx);
        let offline_device = OfflineDevice::try_global(cx);
        let mut subscriptions = vec![cx.observe(&settings, |_, _, cx| cx.notify())];
        subscriptions.extend(
            offline_device
                .as_ref()
                .map(|device| cx.observe(device, |_, _, cx| cx.notify())),
        );
        Self {
            settings,
            offline_device,
            _subscriptions: subscriptions,
        }
    }
}

impl Render for GeneralTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let mode = MainWindow::title_bar_mode(cx);
        let is_tray_enabled = self.settings.read(cx).get().minimize_to_tray;
        let (mode_settings, tray_settings) = (self.settings.clone(), self.settings.clone());
        div()
            .child(render_section_header("Title bar", true, &theme))
            .child(ChoiceList::new(
                "title-bar",
                &MODES,
                Some(format_mode_id(mode)),
                ChoiceStyle::Modes,
                move |id, _, cx| {
                    let Some(mode) = parse_mode(id) else {
                        return;
                    };
                    if mode == MainWindow::title_bar_mode(cx) {
                        return;
                    }
                    mode_settings.update(cx, |settings, cx| settings.set_title_bar_mode(mode, cx))
                },
            ))
            .child(render_section_header("Window", false, &theme))
            .child(
                SettingGroup::new().child(
                    SettingRow::new("close-to-tray", "Close to tray")
                        .subtitle("Minimize to system tray instead of quitting")
                        .control(
                            Switch::new("close-to-tray-switch", is_tray_enabled).on_toggle(
                                move |_, cx| {
                                    tray_settings.update(cx, |settings, cx| {
                                        settings.set_minimize_to_tray(
                                            !settings.get().minimize_to_tray,
                                            cx,
                                        )
                                    })
                                },
                            ),
                        ),
                ),
            )
            .children(self.offline_device.clone().map(DeviceSection::new))
    }
}
