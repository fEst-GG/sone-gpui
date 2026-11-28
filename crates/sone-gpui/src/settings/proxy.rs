use std::cell::Cell;
use std::time::Duration;

use gpui_kit::{App, Context, Task};
use sone_net::proxy::{plan, Capability, HostCaps, ProxyPlan, ProxyStatus};
use sone_net::proxy_http::build_client;
use sone_net::ProxySettings;

use super::AppSettings;
use crate::backend::AppState;
use crate::toast::{ToastKind, Toaster};

pub const PROBE_URL: &str = "https://api.tidal.com/v1/ping";

const TEST_TIMEOUT: Duration = Duration::from_secs(10);
const REACHABILITY_TIMEOUT: Duration = Duration::from_secs(5);

pub(super) struct ProxyState {
    caps: Cell<Option<HostCaps>>,
    probe_caps: fn() -> HostCaps,
    probe_url: String,
    error: Option<String>,
    next_request: u64,
    saved_request: Option<(u64, ProxySettings)>,
    pushed_request: u64,
}

impl Default for ProxyState {
    fn default() -> Self {
        Self {
            caps: Cell::new(None),
            probe_caps: sone_audio::audio::probe_host_caps,
            probe_url: PROBE_URL.to_string(),
            error: None,
            next_request: 0,
            saved_request: None,
            pushed_request: 0,
        }
    }
}

pub fn can_route_dash_audio(proxy: &ProxySettings, caps: &HostCaps) -> bool {
    plan(proxy, caps).is_ok_and(|plan| plan.route(Capability::Dash, caps).is_ok())
}

pub fn is_proxy_submittable(proxy: &ProxySettings) -> bool {
    !proxy.enabled || (!proxy.host.trim().is_empty() && proxy.port > 0)
}

impl AppSettings {
    pub fn proxy_error(&self) -> Option<&str> {
        self.proxy_state.error.as_deref()
    }

    pub fn proxy_status(&self, cx: &App) -> ProxyStatus {
        let http = &AppState::global(cx).http;
        let block = http.client().err();
        ProxyStatus::observed(
            &self.current.proxy,
            &self.host_caps(),
            block.as_ref().map(|block| block.cause.as_str()),
            http.unreachable(),
        )
    }

    pub fn set_proxy(&mut self, proxy: ProxySettings, cx: &mut Context<Self>) {
        self.apply_proxy(proxy, cx).detach();
    }

    fn apply_proxy(&mut self, proxy: ProxySettings, cx: &mut Context<Self>) -> Task<()> {
        let caps = self.refresh_host_caps();
        let http = AppState::global(cx).http.clone();
        let stored = proxy.clone();
        let save_result = self.save(move |settings| settings.proxy = stored);
        let generation = http.claim();
        self.proxy_state.next_request += 1;
        let request = self.proxy_state.next_request;
        cx.spawn(async move |this, cx| {
            if let Err(message) = save_result.await {
                log::error!("[settings] {message}");
                cx.update(|cx| Toaster::show("Settings were not saved", ToastKind::Error, cx));
                return;
            }
            let saved_proxy = proxy.clone();
            this.update(cx, |this, _| {
                let is_newest = this
                    .proxy_state
                    .saved_request
                    .as_ref()
                    .is_none_or(|(newest, _)| *newest < request);
                if is_newest {
                    this.proxy_state.saved_request = Some((request, saved_proxy));
                }
            })
            .ok();
            let candidate = proxy.clone();
            let apply_task = cx.read_global(|state: &AppState, _| {
                state.spawn(async move {
                    tokio::task::spawn_blocking(move || {
                        http.apply_at(generation, &candidate, &caps)
                    })
                    .await
                })
            });
            let outcome = apply_task
                .await
                .and_then(|joined| joined.map_err(|e| e.to_string()))
                .map_err(|e| format!("proxy update task failed: {e}"))
                .and_then(|outcome| outcome.map_err(|block| block.cause));
            if let Err(reason) = &outcome {
                log::warn!("[proxy] settings saved but unusable: {reason}");
            }
            this.update(cx, |this, cx| {
                if this
                    .proxy_state
                    .saved_request
                    .as_ref()
                    .map(|(newest, _)| *newest)
                    == Some(request)
                {
                    this.proxy_state.error = outcome.err();
                }
                this.push_saved_proxy(cx);
                cx.notify();
            })
            .ok();
        })
    }

    pub fn turn_off_proxy(&mut self, cx: &mut Context<Self>) -> Task<()> {
        let proxy = ProxySettings {
            enabled: false,
            ..self.current.proxy.clone()
        };
        self.apply_proxy(proxy, cx)
    }

    pub fn test_proxy(&self, proxy: ProxySettings, cx: &App) -> Task<Result<String, String>> {
        let caps = self.host_caps();
        let url = self.proxy_state.probe_url.clone();
        let test_task =
            AppState::global(cx).spawn(async move { test_connection(proxy, caps, url).await });
        cx.background_executor().spawn(async move {
            test_task
                .await
                .map_err(|e| format!("proxy test task failed: {e}"))?
        })
    }

    pub fn probe_proxy_reachability(&self, cx: &App) -> Task<()> {
        let http = AppState::global(cx).http.clone();
        let url = self.proxy_state.probe_url.clone();
        let probe_task = AppState::global(cx).spawn(async move {
            let (generation, client) = http.client_at();
            let Ok(client) = client else {
                return;
            };
            let outcome = client.get(url).timeout(REACHABILITY_TIMEOUT).send().await;
            let _ = http.observe_at(generation, outcome);
        });
        cx.background_executor().spawn(async move {
            let _ = probe_task.await;
        })
    }

    fn push_saved_proxy(&mut self, cx: &mut Context<Self>) {
        let Some((request, proxy)) = self.proxy_state.saved_request.clone() else {
            return;
        };
        if request <= self.proxy_state.pushed_request {
            return;
        }
        self.proxy_state.pushed_request = request;
        AppState::global(cx).audio_commands.set_proxy(&proxy);
        let can_stream_dash = can_route_dash_audio(&proxy, &self.host_caps());
        self.player.update(cx, |player, cx| {
            player.handle_proxy_change(can_stream_dash, cx)
        });
    }

    #[cfg(test)]
    pub(crate) fn use_test_proxy_probe(&mut self, url: &str) {
        self.proxy_state.probe_caps = HostCaps::assume_all_present;
        self.proxy_state.probe_url = url.to_string();
    }

    fn host_caps(&self) -> HostCaps {
        let caps = self
            .proxy_state
            .caps
            .get()
            .unwrap_or_else(|| (self.proxy_state.probe_caps)());
        self.proxy_state.caps.set(Some(caps));
        caps
    }

    fn refresh_host_caps(&self) -> HostCaps {
        let caps = (self.proxy_state.probe_caps)();
        self.proxy_state.caps.set(Some(caps));
        caps
    }
}

async fn test_connection(
    proxy: ProxySettings,
    caps: HostCaps,
    url: String,
) -> Result<String, String> {
    let client = tokio::task::spawn_blocking(move || -> Result<_, String> {
        let plan = plan(&proxy, &caps).map_err(|e| e.to_string())?;
        if plan == ProxyPlan::Direct {
            return Err("No proxy configured — enable one before testing".to_string());
        }
        build_client(&plan, &caps).map_err(|e| e.cause)
    })
    .await
    .map_err(|e| format!("proxy test task failed: {e}"))??;
    match client.get(url).timeout(TEST_TIMEOUT).send().await {
        Ok(response) => {
            let status = response.status();
            if status.is_success() || matches!(status.as_u16(), 404 | 401) {
                Ok("Connection successful".to_string())
            } else {
                Ok(format!("Tidal responded with status {status}"))
            }
        }
        Err(e) => Err(format!(
            "Connection failed: {}",
            sone_core::error::format_error_chain(&e)
        )),
    }
}
