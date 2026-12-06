use gpui_kit::*;
use sone_core::SoneError;
use tidal_client::tidal_api::TidalDevice;

use super::{flatten, DeviceList, DevicePrompt, OfflineDevice, DEVICE_LIMIT};
use crate::backend::AppState;
use crate::settings_sheet::{SettingsHost, TabId};
use crate::toast::{ToastKind, Toaster};

impl OfflineDevice {
    pub fn toggle_device_list(&mut self, cx: &mut Context<Self>) {
        match self.device_list {
            Some(_) => self.device_list = None,
            None => self.load_device_list(cx),
        }
        cx.notify();
    }

    pub(super) fn load_device_list(&mut self, cx: &mut Context<Self>) {
        self.device_list = Some(DeviceList::Pending);
        self.list_generation += 1;
        let list_generation = self.list_generation;
        let devices_request = request_devices(cx);
        cx.spawn(async move |this, cx| {
            let result = devices_request.await;
            this.update(cx, |this, cx| {
                this.finish_device_list(result, list_generation, cx)
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn check_device_limit(&mut self, session_generation: usize, cx: &mut Context<Self>) {
        let devices_request = request_devices(cx);
        cx.spawn(async move |this, cx| {
            let result = devices_request.await;
            this.update(cx, |this, cx| {
                if this.session_generation != session_generation {
                    return;
                }
                let own_id = this.this_device(cx).map(|own_device| own_device.id);
                let is_limit = result.is_ok_and(|devices| {
                    devices.len() >= DEVICE_LIMIT
                        && devices.iter().all(|device| Some(device.id) != own_id)
                });
                if let Some(refusal) = this.refusal.as_mut().filter(|_| is_limit) {
                    refusal.is_limit = true;
                    this.prompt.get_or_insert(DevicePrompt::DeviceLimit);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn finish_device_list(
        &mut self,
        result: Result<Vec<TidalDevice>, SoneError>,
        list_generation: usize,
        cx: &mut Context<Self>,
    ) {
        if self.device_list.is_none() || self.list_generation != list_generation {
            return;
        }
        self.device_list = Some(match result {
            Ok(devices) => DeviceList::Ready(devices),
            Err(error) => {
                log::warn!(
                    "[offline] the devices were not loaded: {}",
                    error.log_safe()
                );
                DeviceList::Unavailable
            }
        });
        cx.notify();
    }

    pub fn ask_deauthorization(&mut self, device: TidalDevice, cx: &mut Context<Self>) {
        self.prompt = Some(DevicePrompt::Deauthorization(device));
        cx.notify();
    }

    pub fn confirm_deauthorization(&mut self, cx: &mut Context<Self>) {
        let Some(DevicePrompt::Deauthorization(device)) = self.prompt.take() else {
            return;
        };
        let is_this_device = self
            .this_device(cx)
            .is_some_and(|own_device| own_device.id == device.id);
        match is_this_device {
            true => self.turn_off(cx),
            false => self.deauthorize(device, cx),
        }
        cx.notify();
    }

    fn deauthorize(&mut self, device: TidalDevice, cx: &mut Context<Self>) {
        let client = AppState::global(cx).tidal_client.clone();
        let device_id = device.id;
        let removal = AppState::global(cx)
            .spawn(async move { client.deauthorize_offline_device(device_id).await });
        let session_generation = self.session_generation;
        cx.spawn(async move |this, cx| {
            let result = flatten(removal.await);
            this.update(cx, |this, cx| {
                if this.session_generation != session_generation {
                    return;
                }
                if let Err(error) = &result {
                    log::warn!(
                        "[offline] the device was not deauthorized: {}",
                        error.log_safe()
                    );
                    let message = format!("Couldn't deauthorize \"{}\"", device.name);
                    Toaster::show(message, ToastKind::Error, cx);
                }
                if this.device_list.is_some() {
                    this.load_device_list(cx);
                }
                if result.is_ok() && this.is_refused() {
                    this.refusal = None;
                    this.ensure_registered(cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn manage_devices(&mut self, cx: &mut Context<Self>) {
        self.prompt = None;
        SettingsHost::global(cx).update(cx, |host, cx| host.open(TabId::General, cx));
        self.load_device_list(cx);
        cx.notify();
    }
}

fn request_devices(
    cx: &App,
) -> impl std::future::Future<Output = Result<Vec<TidalDevice>, SoneError>> + 'static {
    let client = AppState::global(cx).tidal_client.clone();
    let request = AppState::global(cx).spawn(async move {
        let user_id = client.user_id().ok_or(SoneError::NotAuthenticated)?;
        if client.session_device().is_none() {
            client.get_session_info().await?;
        }
        client.fetch_authorized_devices(user_id).await
    });
    async move { flatten(request.await) }
}
