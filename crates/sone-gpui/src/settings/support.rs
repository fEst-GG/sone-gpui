use gpui_kit::{App, Global};

use super::AppSettings;

pub struct GaplessSupport(pub bool);

impl Global for GaplessSupport {}

impl AppSettings {
    pub fn is_gapless_supported(cx: &App) -> bool {
        cx.try_global::<GaplessSupport>()
            .is_some_and(|support| support.0)
    }

    pub fn is_output_switching(&self) -> bool {
        self.is_output_switching
    }
}
