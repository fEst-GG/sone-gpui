use gpui_kit::*;

use super::content::ContentKind;
use super::PlaybackTab;
use crate::appearance::DerivedTheme;
use crate::playback::ContentPrefs;
use crate::settings::AppSettings;
use crate::settings_sheet::controls::{SettingGroup, SettingRow, Switch};

const NOT_SUPPORTED: &str = "Not available with this GStreamer installation";
const NORMAL_MODE_ONLY: &str = "Available in normal mode only";
const BIT_PERFECT_ACTIVE: &str = "Disabled in bit-perfect mode";
pub(super) const SWITCHING: &str = "The output is switching";

impl PlaybackTab {
    pub(super) fn render_playback_group(
        &self,
        tab: &Entity<Self>,
        cx: &mut Context<Self>,
    ) -> SettingGroup {
        let theme = *DerivedTheme::global(cx);
        let settings = self.settings.read(cx).get().clone();
        let is_switching = self.settings.read(cx).is_output_switching();
        let is_autoplay = self.player.read(cx).is_autoplay_enabled();
        let prefs = ContentPrefs::current(cx);
        let is_supported = AppSettings::is_gapless_supported(cx);
        let is_special_output = settings.exclusive_mode || settings.bit_perfect;
        let gapless_reason = describe_gapless_block(is_supported, is_special_output);
        let normalize_reason = describe_normalize_block(settings.bit_perfect, is_switching);
        let player = self.player.clone();
        let gapless_settings = self.settings.clone();
        let normalize_settings = self.settings.clone();
        let lyrics_settings = self.settings.clone();
        let unofficial_settings = self.settings.clone();
        let normalization_subtitle = match settings.bit_perfect {
            true => "Disabled while bit-perfect output is on",
            false => "Even out volume differences between tracks",
        };
        SettingGroup::new()
            .inset_shadow()
            .child(
                SettingRow::new("autoplay", "Autoplay")
                    .subtitle("Play similar tracks when the queue ends")
                    .control(Switch::new("autoplay-switch", is_autoplay).on_toggle(
                        move |_, cx| {
                            player.update(cx, |player, cx| {
                                player.set_autoplay(!player.is_autoplay_enabled(), cx)
                            })
                        },
                    )),
            )
            .child(
                SettingRow::new("gapless", render_gapless_title(&theme))
                    .subtitle("Seamless transitions between continuous tracks")
                    .disabled(gapless_reason.map(Into::into))
                    .control(
                        Switch::new(
                            "gapless-switch",
                            settings.gapless && gapless_reason.is_none(),
                        )
                        .disabled(gapless_reason.is_some())
                        .on_toggle(move |_, cx| {
                            gapless_settings.update(cx, |settings, cx| {
                                settings.set_gapless(!settings.get().gapless, cx)
                            })
                        }),
                    ),
            )
            .child(
                SettingRow::new("normalize", "Normalize volume")
                    .subtitle(normalization_subtitle)
                    .disabled(normalize_reason.map(Into::into))
                    .control(
                        Switch::new("normalize-switch", settings.volume_normalization)
                            .disabled(normalize_reason.is_some())
                            .on_toggle(move |_, cx| {
                                normalize_settings.update(cx, |settings, cx| {
                                    let is_enabled = !settings.get().volume_normalization;
                                    if let Err(message) =
                                        settings.set_volume_normalization(is_enabled, cx)
                                    {
                                        log::warn!("[settings] {message}");
                                    }
                                })
                            }),
                    ),
            )
            .child(self.render_content_row(ContentKind::Explicit, prefs.allow_explicit, tab))
            .child(self.render_content_row(ContentKind::Ai, prefs.allow_ai, tab))
            .child(
                SettingRow::new("extra-lyrics", "Extra lyrics sources")
                    .subtitle("Look up lyrics on LRCLIB when TIDAL has none or no synced ones")
                    .control(
                        Switch::new("extra-lyrics-switch", settings.extra_lyrics_sources)
                            .on_toggle(move |_, cx| {
                                lyrics_settings.update(cx, |settings, cx| {
                                    let is_enabled = !settings.get().extra_lyrics_sources;
                                    settings.set_extra_lyrics_sources(is_enabled, cx)
                                })
                            }),
                    ),
            )
            .child(
                SettingRow::new("unofficial-lyrics", "Unofficial lyrics sources")
                    .subtitle("Also ask NetEase; not an official service, so it may stop working")
                    .control(
                        Switch::new(
                            "unofficial-lyrics-switch",
                            settings.unofficial_lyrics_sources,
                        )
                        .on_toggle(move |_, cx| {
                            unofficial_settings.update(cx, |settings, cx| {
                                let is_enabled = !settings.get().unofficial_lyrics_sources;
                                settings.set_unofficial_lyrics_sources(is_enabled, cx)
                            })
                        }),
                    ),
            )
    }

    fn render_content_row(
        &self,
        kind: ContentKind,
        is_allowed: bool,
        tab: &Entity<Self>,
    ) -> SettingRow {
        let tab = tab.clone();
        let (id, title, subtitle, switch_id) = match kind {
            ContentKind::Explicit => (
                "explicit",
                "Allow explicit content",
                "Allow playing tracks marked as explicit",
                "explicit-switch",
            ),
            ContentKind::Ai => (
                "ai",
                "Allow AI content",
                "Allow playing tracks labeled as AI-generated",
                "ai-switch",
            ),
        };
        SettingRow::new(id, title).subtitle(subtitle).control(
            Switch::new(switch_id, is_allowed)
                .on_toggle(move |_, cx| tab.update(cx, |this, cx| this.toggle_content(kind, cx))),
        )
    }
}

fn render_gapless_title(theme: &DerivedTheme) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child("Gapless playback")
        .child(
            div()
                .px_2()
                .py(px(1.))
                .rounded_full()
                .border_1()
                .border_color(theme.accent.alpha(0.35))
                .bg(theme.accent.alpha(0.12))
                .text_size(px(10.))
                .font_weight(crate::appearance::TypeRole::LabelLarge.emphasized_weight())
                .text_color(theme.accent)
                .child("Normal mode"),
        )
}

pub(super) fn describe_gapless_block(
    is_supported: bool,
    is_special_output: bool,
) -> Option<&'static str> {
    match (is_supported, is_special_output) {
        (false, _) => Some(NOT_SUPPORTED),
        (true, true) => Some(NORMAL_MODE_ONLY),
        (true, false) => None,
    }
}

pub(super) fn describe_normalize_block(
    is_bit_perfect: bool,
    is_switching: bool,
) -> Option<&'static str> {
    match (is_bit_perfect, is_switching) {
        (true, _) => Some(BIT_PERFECT_ACTIVE),
        (false, true) => Some(SWITCHING),
        (false, false) => None,
    }
}
