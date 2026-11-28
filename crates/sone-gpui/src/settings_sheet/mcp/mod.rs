mod parts;
#[cfg(test)]
mod tests;

use std::rc::Rc;
use std::time::Duration;

use gpui_kit::*;
use sone_services::mcp::McpStatus;

use super::controls::{render_section_header, ConfirmPrompt, Handler, SettingRow, Switch};
use crate::appearance::DerivedTheme;
use crate::mcp::McpHost;
use crate::settings::AppSettings;

const COPY_FEEDBACK_DURATION: Duration = Duration::from_millis(1500);
const MASK: char = '•';

#[derive(Clone, Copy, PartialEq)]
enum CopyTarget {
    Url,
    ClientConfig,
}

pub struct McpTab {
    settings: Entity<AppSettings>,
    host: Entity<McpHost>,
    is_token_shown: bool,
    is_confirming: bool,
    copy_feedback: Option<CopyTarget>,
    _copy_task: Option<Task<()>>,
    _subscriptions: [Subscription; 2],
}

fn find_token(url: &str) -> &str {
    url.split('/').nth(3).unwrap_or_default()
}

fn mask_url(url: &str, is_token_shown: bool) -> String {
    let token = find_token(url);
    if is_token_shown || token.is_empty() {
        return url.to_string();
    }
    let mask: String = std::iter::repeat_n(MASK, token.chars().count()).collect();
    url.replacen(token, &mask, 1)
}

fn format_client_config(url: &str) -> String {
    format!(
        "{{\n  \"mcpServers\": {{\n    \"sone\": {{\n      \"type\": \"http\",\n      \"url\": \"{url}\"\n    }}\n  }}\n}}"
    )
}

impl McpTab {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let settings = AppSettings::global(cx);
        let host = McpHost::global(cx);
        let subscriptions = [
            cx.observe(&settings, |_, _, cx| cx.notify()),
            cx.observe(&host, |_, _, cx| cx.notify()),
        ];
        Self {
            settings,
            host,
            is_token_shown: false,
            is_confirming: false,
            copy_feedback: None,
            _copy_task: None,
            _subscriptions: subscriptions,
        }
    }

    fn find_running_url(&self, cx: &App) -> Option<String> {
        match self.host.read(cx).status() {
            McpStatus::Running { url } => Some(url.clone()),
            McpStatus::Stopped | McpStatus::Failed { .. } => None,
        }
    }

    fn toggle_enabled(&mut self, cx: &mut Context<Self>) {
        self.is_token_shown = false;
        let is_enabled = !self.settings.read(cx).get().mcp_enabled;
        self.settings
            .update(cx, |settings, cx| settings.set_mcp_enabled(is_enabled, cx));
        cx.notify();
    }

    fn toggle_token(&mut self, cx: &mut Context<Self>) {
        self.is_token_shown = !self.is_token_shown;
        cx.notify();
    }

    fn copy(&mut self, target: CopyTarget, cx: &mut Context<Self>) {
        let Some(url) = self.find_running_url(cx) else {
            return;
        };
        let text = match target {
            CopyTarget::Url => url,
            CopyTarget::ClientConfig => format_client_config(&url),
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.copy_feedback = Some(target);
        self._copy_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPY_FEEDBACK_DURATION).await;
            this.update(cx, |this, cx| {
                this.copy_feedback = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn set_confirming(&mut self, is_confirming: bool, cx: &mut Context<Self>) {
        self.is_confirming = is_confirming;
        cx.notify();
    }

    fn regenerate(&mut self, cx: &mut Context<Self>) {
        self.is_confirming = false;
        self.is_token_shown = false;
        self.host.update(cx, |host, cx| host.regenerate_token(cx));
        cx.notify();
    }

    fn make_handler(
        tab: &Entity<Self>,
        action: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Handler {
        let tab = tab.clone();
        Rc::new(move |_, cx| tab.update(cx, |this, cx| action(this, cx)))
    }

    pub fn render_prompt(&self, tab: &Entity<Self>) -> Option<ConfirmPrompt> {
        self.is_confirming.then(|| {
            ConfirmPrompt::new(
                "mcp-regenerate",
                "Regenerate token?",
                "Any connected MCP clients will need to reconnect with the new URL.",
                ("Cancel", "Regenerate"),
                (
                    Self::make_handler(tab, |this, cx| this.set_confirming(false, cx)),
                    Self::make_handler(tab, |this, cx| this.regenerate(cx)),
                ),
            )
        })
    }
}

impl Render for McpTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let is_enabled = self.settings.read(cx).get().mcp_enabled;
        let is_regenerating = self.host.read(cx).is_regenerating();
        let tab = cx.entity();
        div()
            .child(render_section_header("MCP", true, &theme))
            .child(
                SettingRow::new("mcp", "MCP server")
                    .subtitle("Expose SONE to AI clients that support MCP")
                    .control(
                        Switch::new("mcp-switch", is_enabled)
                            .disabled(is_regenerating)
                            .on_toggle(move |_, cx| {
                                tab.update(cx, |tab, cx| tab.toggle_enabled(cx))
                            }),
                    ),
            )
            .child(self.render_panel(is_enabled, &theme, cx))
    }
}
