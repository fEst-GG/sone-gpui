use gpui_kit::{Context, Task};
use sone_audio::audio::{list_alsa_devices, AudioDevice};

use super::AppSettings;
use crate::backend::AppState;

pub(super) struct DeviceList {
    pub(super) source: fn() -> Result<Vec<AudioDevice>, String>,
    cache: Option<Vec<AudioDevice>>,
}

impl Default for DeviceList {
    fn default() -> Self {
        Self {
            source: list_alsa_devices,
            cache: None,
        }
    }
}

impl AppSettings {
    pub fn list_output_devices(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Task<Result<Vec<AudioDevice>, String>> {
        if let Some(cached) = &self.devices.cache {
            return Task::ready(Ok(cached.clone()));
        }
        let source = self.devices.source;
        let listing =
            AppState::global(cx).spawn(async move { tokio::task::spawn_blocking(source).await });
        cx.spawn(async move |this, cx| {
            let devices = listing
                .await?
                .map_err(|e| format!("the device listing task failed: {e}"))??;
            this.update(cx, |this, _| this.devices.cache = Some(devices.clone()))
                .ok();
            Ok(devices)
        })
    }

    pub fn forget_output_devices(&mut self) {
        self.devices.cache = None;
    }

    pub(super) fn select_default_device(&mut self, cx: &mut Context<Self>) {
        if self.device.is_some() {
            return;
        }
        let listing = self.list_output_devices(cx);
        cx.spawn(async move |this, cx| {
            let devices = match listing.await {
                Ok(devices) => devices,
                Err(message) => {
                    log::warn!("[settings] the output devices could not be listed: {message}");
                    return;
                }
            };
            let Some(first) = devices.first() else {
                return;
            };
            this.update(cx, |this, cx| {
                if this.device.is_none() {
                    this.set_exclusive_device(&first.id, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    #[cfg(test)]
    pub(crate) fn use_test_devices(&mut self, source: fn() -> Result<Vec<AudioDevice>, String>) {
        self.devices.source = source;
        self.devices.cache = None;
    }
}
