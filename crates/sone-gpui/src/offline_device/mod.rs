mod devices;
mod prompts;
mod section;
mod switch;
#[cfg(test)]
mod tests;

use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::*;
use sone_core::{ErrorKind, SoneError};
use tidal_client::tidal_api::{TidalClient, TidalDevice};

use crate::backend::AppState;

pub use section::DeviceSection;

pub const NO_REGISTRATION_VARIABLE: &str = "SONE_NO_OFFLINE_REGISTRATION";
const DEREGISTRATION_TIMEOUT: Duration = Duration::from_secs(5);
const DEVICE_LIMIT: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceList {
    Pending,
    Ready(Vec<TidalDevice>),
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DevicePrompt {
    DeviceLimit,
    Deauthorization(TidalDevice),
    DownloadRemoval,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refusal {
    pub sub_status: Option<i64>,
    pub is_limit: bool,
}

pub struct OfflineDevice {
    is_enabled: bool,
    is_blocked: bool,
    is_registering: bool,
    refusal: Option<Refusal>,
    device_list: Option<DeviceList>,
    list_generation: usize,
    session_generation: usize,
    prompt: Option<DevicePrompt>,
    registration_lock: Arc<tokio::sync::Mutex<()>>,
    stored_preference: Arc<AtomicBool>,
}

struct GlobalOfflineDevice(Entity<OfflineDevice>);

impl Global for GlobalOfflineDevice {}

impl OfflineDevice {
    pub fn init(is_enabled: bool, is_blocked: bool, cx: &mut App) {
        let device = cx.new(|_| Self {
            is_enabled,
            is_blocked,
            is_registering: false,
            refusal: None,
            device_list: None,
            list_generation: 0,
            session_generation: 0,
            prompt: None,
            registration_lock: Arc::default(),
            stored_preference: Arc::new(AtomicBool::new(is_enabled)),
        });
        cx.set_global(GlobalOfflineDevice(device));
    }

    pub fn try_global(cx: &App) -> Option<Entity<Self>> {
        cx.try_global::<GlobalOfflineDevice>()
            .map(|global| global.0.clone())
    }

    pub fn register(cx: &mut App) {
        if let Some(device) = Self::try_global(cx) {
            device.update(cx, |device, cx| device.ensure_registered(cx));
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.is_enabled && !self.is_blocked
    }

    pub fn is_blocked(&self) -> bool {
        self.is_blocked
    }

    pub fn is_registering(&self) -> bool {
        self.is_registering
    }

    pub fn is_refused(&self) -> bool {
        self.refusal.is_some()
    }

    pub fn refusal(&self) -> Option<Refusal> {
        self.refusal
    }

    pub fn device_list(&self) -> Option<&DeviceList> {
        self.device_list.as_ref()
    }

    pub fn this_device(&self, cx: &App) -> Option<TidalDevice> {
        AppState::global(cx).tidal_client.session_device()
    }

    fn ensure_registered(&mut self, cx: &mut Context<Self>) {
        let is_authorized = self
            .this_device(cx)
            .is_some_and(|device| device.is_authorized_for_offline);
        if !self.is_enabled() || self.is_registering || self.is_refused() || is_authorized {
            return;
        }
        self.is_registering = true;
        cx.notify();
        let client = AppState::global(cx).tidal_client.clone();
        let registration_lock = self.registration_lock.clone();
        let registration = AppState::global(cx).spawn(async move {
            let _registration = registration_lock.lock().await;
            client
                .register_offline_device(&describe_device_name())
                .await
        });
        let session_generation = self.session_generation;
        cx.spawn(async move |this, cx| {
            let result = flatten(registration.await);
            this.update(cx, |this, cx| {
                this.finish_registration(result, session_generation, cx)
            })
            .ok();
        })
        .detach();
    }

    fn finish_registration(
        &mut self,
        result: Result<TidalDevice, SoneError>,
        session_generation: usize,
        cx: &mut Context<Self>,
    ) {
        if session_generation != self.session_generation {
            return;
        }
        self.is_registering = false;
        match result {
            Ok(device) => {
                match device.is_authorized_for_offline {
                    true => log::info!("[offline] this computer is authorized for offline use"),
                    false => log::warn!("[offline] TIDAL kept this computer unauthorized"),
                }
                if self.device_list.is_some() {
                    self.load_device_list(cx);
                }
            }
            Err(error) if is_refusal(&error) && self.is_enabled() => {
                log::warn!(
                    "[offline] this computer was not authorized: {}",
                    describe_refusal(&error)
                );
                self.refusal = Some(Refusal {
                    sub_status: parse_sub_status(&error),
                    is_limit: false,
                });
                self.check_device_limit(session_generation, cx);
            }
            Err(error) => log::warn!(
                "[offline] authorization waits for the next download: {}",
                error.log_safe()
            ),
        }
        cx.notify();
    }

    pub fn registration_lock(&self) -> Arc<tokio::sync::Mutex<()>> {
        self.registration_lock.clone()
    }

    pub fn reset_session(cx: &mut App) {
        if let Some(device) = Self::try_global(cx) {
            device.update(cx, |device, cx| {
                device.session_generation += 1;
                device.is_registering = false;
                device.refusal = None;
                device.device_list = None;
                device.prompt = None;
                cx.notify();
            });
        }
    }

    pub fn dismiss_prompt(&mut self, cx: &mut Context<Self>) {
        self.prompt = None;
        cx.notify();
    }
}

pub fn is_blocked_by_environment() -> bool {
    std::env::var_os(NO_REGISTRATION_VARIABLE).is_some_and(|value| value == "1")
}

pub async fn deregister(client: &TidalClient, registration_lock: &tokio::sync::Mutex<()>) {
    let registration = tokio::time::timeout(DEREGISTRATION_TIMEOUT, registration_lock.lock());
    let Ok(_registration) = registration.await else {
        log::warn!("[offline] sign-out kept this computer authorized: the registration hangs");
        return;
    };
    let removal = client.deregister_offline_device();
    match tokio::time::timeout(DEREGISTRATION_TIMEOUT, removal).await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => log::warn!(
            "[offline] sign-out kept this computer authorized: {}",
            error.log_safe()
        ),
        Err(_) => log::warn!("[offline] sign-out kept this computer authorized: no answer"),
    }
}

fn describe_device_name() -> String {
    let hostname = std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
    match hostname.trim() {
        "" => "SONE".into(),
        hostname => format!("SONE on {hostname}"),
    }
}

fn describe_refusal(error: &SoneError) -> String {
    let SoneError::Api { status, body } = error else {
        return error.log_safe();
    };
    let reply = serde_json::from_str::<serde_json::Value>(body).unwrap_or_default();
    format!(
        "API error (status {status}, subStatus {}, userMessage {})",
        reply["subStatus"], reply["userMessage"]
    )
}

fn parse_sub_status(error: &SoneError) -> Option<i64> {
    let SoneError::Api { body, .. } = error else {
        return None;
    };
    serde_json::from_str::<serde_json::Value>(body).ok()?["subStatus"].as_i64()
}

fn is_refusal(error: &SoneError) -> bool {
    matches!(error.kind(), ErrorKind::Rejected | ErrorKind::Conflict)
}

fn flatten<T>(result: Result<Result<T, SoneError>, String>) -> Result<T, SoneError> {
    result
        .map_err(SoneError::Interrupted)
        .and_then(|result| result)
}
