use gpui_kit::{AppContext, TestAppContext, VisualTestContext};

use super::setter_tests::{advance_until, open_with, read_stored, Fixture};
use super::AppSettings;
use crate::backend::AppState;
use crate::playback::AudioCall;

fn restart(fixture: &Fixture, cx: &mut VisualTestContext) -> gpui_kit::Entity<AppSettings> {
    let player = fixture.player.clone();
    let file = cx.update(|_, cx| AppState::global(cx).settings_file.clone());
    let current = file.load().unwrap();
    let (restarted_file, changes) = super::SettingsFile::new(
        file.path().to_path_buf(),
        cx.update(|_, cx| AppState::global(cx).crypto.clone()),
    );
    cx.update(|_, cx| cx.new(|cx| AppSettings::new(restarted_file, current, player, changes, cx)))
}

#[gpui_kit::test]
fn leaving_bit_perfect_after_a_restart_restores_the_normalization(cx: &mut TestAppContext) {
    let (fixture, cx) = open_with(cx, |settings| {
        settings.volume = 0.4;
        settings.volume_normalization = true;
    });
    fixture
        .settings
        .update(cx, |settings, cx| settings.set_bit_perfect(true, cx));
    advance_until(cx, |cx| {
        cx.update(|_, cx| {
            AppState::global(cx)
                .audio_commands
                .calls()
                .contains(&AudioCall::SetBitPerfect { is_enabled: true })
        })
    });
    assert!(!read_stored(cx).volume_normalization);

    let restarted_settings = restart(&fixture, cx);
    restarted_settings.update(cx, |settings, cx| settings.set_bit_perfect(false, cx));
    advance_until(cx, |cx| read_stored(cx).volume_normalization);

    assert!(!read_stored(cx).bit_perfect);
    advance_until(cx, |cx| {
        fixture
            .player
            .read_with(cx, |player, _| player.is_normalization_enabled())
    });
}
