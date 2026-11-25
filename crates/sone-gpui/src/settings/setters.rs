use gpui_kit::Context;

use super::AppSettings;
use crate::backend::AppState;
use crate::reports::PlayReports;
use crate::tray::Tray;

const QUALITIES: [&str; 3] = ["HI_RES_LOSSLESS", "LOSSLESS", "HIGH"];

#[allow(dead_code)]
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
            move |_, cx| PlayReports::set_play_reporting(is_enabled, cx),
            cx,
        );
    }
}
