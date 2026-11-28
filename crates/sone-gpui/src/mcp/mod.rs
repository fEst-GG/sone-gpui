mod sanitize;
#[cfg(test)]
mod tests;
mod tools;

use gpui_kit::*;
use sone_services::mcp::{generate_token, McpConfig, McpService, McpStatus, ToolCall};
use tokio::sync::mpsc::UnboundedReceiver;

use crate::backend::AppState;
use crate::playback::Player;
use crate::settings::AppSettings;
use tools::run_tool;

const UNSAVED_TOKEN_MESSAGE: &str = "The new token could not be saved";

pub struct McpHost {
    service: McpService,
    player: Entity<Player>,
    settings: Entity<AppSettings>,
    status: McpStatus,
    requested_config: Option<McpConfig>,
    pending_token: Option<String>,
    is_regenerating: bool,
    regeneration_error: Option<String>,
    _tasks: [Task<()>; 2],
    _subscriptions: [Subscription; 2],
}

struct ActiveMcpHost(Entity<McpHost>);

impl Global for ActiveMcpHost {}

impl McpHost {
    pub fn init(player: Entity<Player>, cx: &mut App) {
        let runtime = AppState::global(cx).runtime_handle();
        let (service, statuses, calls) = McpService::spawn(&runtime);
        let host = Self::create(service, statuses, calls, player, cx);
        cx.set_global(ActiveMcpHost(host));
    }

    fn create(
        service: McpService,
        statuses: UnboundedReceiver<McpStatus>,
        calls: UnboundedReceiver<ToolCall>,
        player: Entity<Player>,
        cx: &mut App,
    ) -> Entity<Self> {
        let settings = AppSettings::global(cx);
        cx.new(|cx| {
            let status_task = cx.spawn(async move |this: WeakEntity<Self>, cx| {
                let mut statuses = statuses;
                while let Some(status) = statuses.recv().await {
                    let is_alive = this
                        .update(cx, |this, cx| {
                            this.status = status;
                            cx.notify();
                        })
                        .is_ok();
                    if !is_alive {
                        break;
                    }
                }
            });
            let call_task = cx.spawn(async move |this: WeakEntity<Self>, cx| {
                let mut calls = calls;
                while let Some(ToolCall {
                    name,
                    arguments,
                    reply,
                }) = calls.recv().await
                {
                    let task =
                        this.update(cx, |this, cx| run_tool(name, arguments, &this.player, cx));
                    let Ok(task) = task else {
                        break;
                    };
                    cx.spawn(async move |_| {
                        let _ = reply.send(task.await);
                    })
                    .detach();
                }
            });
            let subscriptions = [
                cx.observe(&settings, |this, _, cx| this.apply_settings(cx)),
                cx.on_app_quit(|this, _| {
                    let done_receiver = this.service.quit();
                    async move {
                        let _ = done_receiver.await;
                    }
                }),
            ];
            let mut host = Self {
                service,
                player,
                settings,
                status: McpStatus::Stopped,
                requested_config: None,
                pending_token: None,
                is_regenerating: false,
                regeneration_error: None,
                _tasks: [status_task, call_task],
                _subscriptions: subscriptions,
            };
            host.apply_settings(cx);
            host
        })
    }

    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<ActiveMcpHost>().0.clone()
    }

    pub fn status(&self) -> &McpStatus {
        &self.status
    }

    pub fn is_regenerating(&self) -> bool {
        self.is_regenerating
    }

    pub fn regeneration_error(&self) -> Option<&str> {
        self.regeneration_error.as_deref()
    }

    pub fn regenerate_token(&mut self, cx: &mut Context<Self>) {
        if self.is_regenerating {
            return;
        }
        let token = generate_token();
        self.regeneration_error = None;
        let Some(current_config) = self.requested_config.clone() else {
            self.save_token(token, cx);
            return;
        };
        let next_config = McpConfig {
            port: current_config.port,
            token: token.clone(),
        };
        let result_receiver = self.service.replace(next_config.clone(), current_config);
        self.is_regenerating = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = result_receiver.await;
            this.update(cx, |this, cx| {
                this.is_regenerating = false;
                match result {
                    Ok(Ok(())) => {
                        this.requested_config = Some(next_config);
                        this.save_token(token, cx);
                    }
                    Ok(Err(message)) => this.regeneration_error = Some(message),
                    Err(_) => {}
                }
                this.apply_settings(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn save_token(&mut self, token: String, cx: &mut Context<Self>) {
        self.pending_token = Some(token.clone());
        let host = cx.weak_entity();
        let on_failure = move |cx: &mut App| {
            cx.defer(move |cx| {
                host.update(cx, |host, cx| host.drop_unsaved_token(cx)).ok();
            })
        };
        self.settings.update(cx, |settings, cx| {
            settings.set_mcp_token(&token, on_failure, cx)
        });
    }

    fn drop_unsaved_token(&mut self, cx: &mut Context<Self>) {
        let has_stored_token = !self.settings.read(cx).get().mcp_token.is_empty();
        if has_stored_token {
            self.pending_token = None;
            self.apply_settings(cx);
        }
        self.regeneration_error = Some(UNSAVED_TOKEN_MESSAGE.into());
        cx.notify();
    }

    fn apply_settings(&mut self, cx: &mut Context<Self>) {
        let settings = self.settings.read(cx).get();
        let (is_enabled, port) = (settings.mcp_enabled, settings.mcp_port);
        let stored_token = settings.mcp_token.clone();
        if self.pending_token.as_ref() == Some(&stored_token) {
            self.pending_token = None;
        }
        if is_enabled && stored_token.is_empty() && self.pending_token.is_none() {
            self.save_token(generate_token(), cx);
        }
        let token = self.pending_token.clone().unwrap_or(stored_token);
        let requested_config = is_enabled.then_some(McpConfig { port, token });
        if requested_config == self.requested_config {
            return;
        }
        self.requested_config = requested_config.clone();
        self.regeneration_error = None;
        self.service.configure(requested_config);
    }
}
