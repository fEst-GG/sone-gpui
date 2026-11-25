mod refresh;
#[cfg(test)]
mod tests;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::controls::{render_section_header, ActionButton, ButtonKind, SettingRow, Switch};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::logs::LogSettings;
use crate::signal_path::MONO;
use refresh::refresh_app;

const LOG_FOLDER_LABEL: &str = "~/.config/sone/logs";

pub struct UtilitiesTab {
    is_logging_enabled: bool,
}

impl UtilitiesTab {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            is_logging_enabled: LogSettings::get(cx).is_none_or(|settings| settings.is_enabled()),
        }
    }

    fn toggle_logging(&mut self, cx: &mut Context<Self>) {
        let is_enabled = !self.is_logging_enabled;
        if let Some(settings) = LogSettings::get(cx) {
            if let Err(error) = settings.set_enabled(is_enabled) {
                log::warn!("[logging] the toggle was not saved: {error}");
                return;
            }
        }
        self.is_logging_enabled = is_enabled;
        cx.notify();
    }
}

fn open_log_folder(cx: &mut App) {
    let Some(settings) = LogSettings::get(cx) else {
        return;
    };
    match settings.prepare_directory() {
        Ok(directory) => cx.open_url(&format!("file://{}", encode_path(directory))),
        Err(error) => log::warn!("[logging] the log folder was not opened: {error}"),
    }
}

fn encode_path(path: &std::path::Path) -> String {
    path.to_string_lossy()
        .bytes()
        .map(|byte| match byte {
            b'/' | b'-' | b'.' | b'_' | b'~' => char::from(byte).to_string(),
            byte if byte.is_ascii_alphanumeric() => char::from(byte).to_string(),
            byte => format!("%{byte:02X}"),
        })
        .collect()
}

fn render_log_folder(theme: &DerivedTheme) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .px(px(11.))
        .py_2()
        .rounded(px(9.))
        .bg(theme.bg_inset)
        .border_1()
        .border_color(theme.border_subtle)
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .font_family(MONO)
        .text_size(px(11.))
        .text_color(theme.text_secondary)
        .child(LOG_FOLDER_LABEL)
}

impl Render for UtilitiesTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let tab = cx.entity();
        div()
            .child(render_section_header("Utilities", true, &theme))
            .child(
                SettingRow::new("write-logs", "Write logs to disk")
                    .subtitle("Helps when reporting bugs. ~12 MB cap.")
                    .control(
                        Switch::new("write-logs-switch", self.is_logging_enabled).on_toggle(
                            move |_, cx| tab.update(cx, |tab, cx| tab.toggle_logging(cx)),
                        ),
                    ),
            )
            .when(self.is_logging_enabled, |this| {
                this.child(
                    div()
                        .px_4()
                        .pb(px(14.))
                        .child(
                            div()
                                .mb(px(7.))
                                .font_weight(TypeRole::LabelLarge.emphasized_weight())
                                .text_color(theme.text_faint)
                                .text_size(px(10.))
                                .child("LOG FOLDER"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(render_log_folder(&theme))
                                .child(ActionButton::new(
                                    "open-log-folder",
                                    "Open folder",
                                    ButtonKind::Outlined,
                                    std::rc::Rc::new(|_, cx| open_log_folder(cx)),
                                )),
                        ),
                )
            })
            .child(
                div().border_t_1().border_color(theme.border_subtle).child(
                    SettingRow::new("refresh-app", "Refresh App")
                        .subtitle("Clear cache and reload the application")
                        .control(
                            ActionButton::new(
                                "refresh-app-button",
                                "Refresh",
                                ButtonKind::Outlined,
                                std::rc::Rc::new(|_, cx| refresh_app(cx)),
                            )
                            .compact(),
                        ),
                ),
            )
    }
}
