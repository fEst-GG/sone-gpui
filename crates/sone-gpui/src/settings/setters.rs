use gpui_kit::{App, Context};
use tidal_client::settings::MotionSettings;

use super::AppSettings;
use crate::backend::AppState;
use crate::reports::{PlayReports, ReportCommand};
use crate::tray::Tray;

const QUALITIES: [&str; 3] = ["HI_RES_LOSSLESS", "LOSSLESS", "HIGH"];

impl AppSettings {
    pub fn set_max_quality(&mut self, quality: &str, cx: &mut Context<Self>) -> Result<(), String> {
        if !QUALITIES.contains(&quality) {
            return Err(format!("invalid max_quality: {quality}"));
        }
        let quality = quality.to_string();
        let ceiling = quality.clone();
        self.persist_then(
            move |settings| settings.max_quality = quality,
            move |this, cx| {
                AppState::global(cx).offline.set_quality_ceiling(&ceiling);
                this.player
                    .update(cx, |player, cx| player.set_quality_ceiling(ceiling, cx));
            },
            cx,
        );
        Ok(())
    }

    pub fn edit_motion(
        &mut self,
        edit: impl FnOnce(&mut MotionSettings) + Send + 'static,
        on_failure: impl FnOnce(&mut App) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.persist_or_else(
            move |settings| edit(&mut settings.motion),
            |_, _| {},
            move |_, cx| on_failure(cx),
            cx,
        );
    }

    pub fn set_minimize_to_tray(&mut self, is_enabled: bool, cx: &mut Context<Self>) {
        self.persist_then(
            move |settings| settings.minimize_to_tray = is_enabled,
            move |_, cx| Tray::set_minimize_enabled(is_enabled, cx),
            cx,
        );
    }

    pub fn set_report_plays(&mut self, is_enabled: bool, cx: &mut Context<Self>) {
        self.persist_then(
            move |settings| settings.report_plays = is_enabled,
            move |_, cx| PlayReports::send(ReportCommand::SetPlayReporting(is_enabled), cx),
            cx,
        );
    }

    pub fn set_extra_lyrics_sources(&mut self, is_enabled: bool, cx: &mut Context<Self>) {
        self.persist_then(
            move |settings| settings.extra_lyrics_sources = is_enabled,
            |_, _| {},
            cx,
        );
    }

    pub fn set_unofficial_lyrics_sources(&mut self, is_enabled: bool, cx: &mut Context<Self>) {
        self.persist_then(
            move |settings| settings.unofficial_lyrics_sources = is_enabled,
            |_, _| {},
            cx,
        );
    }

    pub fn set_discord_rpc(&mut self, is_enabled: bool, cx: &mut Context<Self>) {
        self.persist_then(
            move |settings| settings.discord_rpc = is_enabled,
            move |_, cx| PlayReports::send(ReportCommand::SetDiscordEnabled(is_enabled), cx),
            cx,
        );
    }

    pub fn set_discord_status_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let text = text.to_string();
        let stored = text.clone();
        self.persist_then(
            move |settings| settings.discord_status_text = stored,
            move |_, cx| PlayReports::send(ReportCommand::SetDiscordStatusText(text), cx),
            cx,
        );
    }

    pub fn set_overlay_enabled(&mut self, is_enabled: bool, cx: &mut Context<Self>) {
        self.persist_then(
            move |settings| settings.overlay_enabled = is_enabled,
            |_, _| {},
            cx,
        );
    }

    pub fn set_overlay_host(&mut self, host: &str, cx: &mut Context<Self>) {
        let host = host.to_string();
        self.persist_then(move |settings| settings.overlay_host = host, |_, _| {}, cx);
    }

    pub fn set_overlay_port(&mut self, port: u16, cx: &mut Context<Self>) {
        self.persist_then(move |settings| settings.overlay_port = port, |_, _| {}, cx);
    }

    pub fn set_mcp_enabled(&mut self, is_enabled: bool, cx: &mut Context<Self>) {
        self.persist_then(
            move |settings| settings.mcp_enabled = is_enabled,
            |_, _| {},
            cx,
        );
    }

    pub fn set_mcp_token(
        &mut self,
        token: &str,
        on_failure: impl FnOnce(&mut App) + 'static,
        cx: &mut Context<Self>,
    ) {
        let token = token.to_string();
        self.persist_or_else(
            move |settings| settings.mcp_token = token,
            |_, _| {},
            move |_, cx| on_failure(cx),
            cx,
        );
    }
}
