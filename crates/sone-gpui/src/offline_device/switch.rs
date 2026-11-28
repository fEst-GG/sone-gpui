use std::sync::atomic::Ordering;

use gpui_kit::*;

use super::{flatten, DevicePrompt, OfflineDevice};
use crate::backend::AppState;
use crate::collection::show_failure;
use crate::offline::Downloads;
use crate::toast::{ToastKind, Toaster};

impl OfflineDevice {
    pub fn set_enabled(&mut self, is_enabled: bool, cx: &mut Context<Self>) {
        if self.is_blocked || self.is_enabled == is_enabled {
            return;
        }
        match is_enabled {
            true => {
                self.is_enabled = true;
                self.is_refused = false;
                self.save_preference(cx);
                if has_downloads(cx) {
                    self.ensure_registered(cx);
                }
            }
            false => self.turn_off(cx),
        }
        cx.notify();
    }

    pub(super) fn turn_off(&mut self, cx: &mut Context<Self>) {
        let was_enabled = self.is_enabled();
        if was_enabled {
            self.is_enabled = false;
            self.save_preference(cx);
        }
        self.deregister(was_enabled, cx);
    }

    fn deregister(&mut self, was_enabled: bool, cx: &mut Context<Self>) {
        let client = AppState::global(cx).tidal_client.clone();
        let registration_lock = self.registration_lock.clone();
        let removal = AppState::global(cx).spawn(async move {
            let _registration = registration_lock.lock().await;
            client.deregister_offline_device().await
        });
        let session_generation = self.session_generation;
        cx.spawn(async move |this, cx| {
            let result = flatten(removal.await);
            this.update(cx, |this, cx| {
                if this.session_generation != session_generation {
                    return;
                }
                if this.device_list.is_some() {
                    this.load_device_list(cx);
                }
                match result {
                    Ok(()) if this.is_enabled() => {
                        if has_downloads(cx) {
                            this.ensure_registered(cx);
                        }
                    }
                    Ok(()) => this.ask_download_removal(cx),
                    Err(error) => {
                        log::warn!(
                            "[offline] this computer was not deauthorized: {}",
                            error.log_safe()
                        );
                        Toaster::show("Couldn't deauthorize this computer", ToastKind::Error, cx);
                        if was_enabled && !this.is_enabled {
                            this.is_enabled = true;
                            this.save_preference(cx);
                        }
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    fn save_preference(&self, cx: &mut Context<Self>) {
        self.stored_preference
            .store(self.is_enabled, Ordering::SeqCst);
        let preference = self.stored_preference.clone();
        let file = AppState::global(cx).settings_file.clone();
        drop(AppState::global(cx).spawn_detached(async move {
            let edit = move || {
                file.update(|stored_settings| {
                    stored_settings.offline_device_registration = preference.load(Ordering::SeqCst)
                })
            };
            if let Ok(Err(message)) = tokio::task::spawn_blocking(edit).await {
                log::warn!("[offline] the device setting was not saved: {message}");
            }
        }));
    }

    fn ask_download_removal(&mut self, cx: &mut Context<Self>) {
        if has_downloads(cx) {
            self.prompt = Some(DevicePrompt::DownloadRemoval);
        }
        cx.notify();
    }

    pub fn remove_downloads(&mut self, cx: &mut Context<Self>) {
        self.prompt = None;
        if let Some(downloads) = Downloads::try_global(cx) {
            let removal = downloads.update(cx, |downloads, cx| downloads.remove_all(cx));
            cx.spawn(async move |_, cx| {
                if let Err(kind) = removal.await {
                    cx.update(|cx| show_failure(kind, "Failed to remove the downloads", cx));
                }
            })
            .detach();
        }
        cx.notify();
    }
}

pub(super) fn has_downloads(cx: &App) -> bool {
    Downloads::try_global(cx).is_some_and(|downloads| !downloads.read(cx).is_empty())
}
