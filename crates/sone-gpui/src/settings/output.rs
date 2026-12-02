use gpui_kit::Context;
use tidal_client::settings::Settings;

use super::previous_output::PreviousOutput;
use super::AppSettings;
use crate::backend::AppState;
use crate::playback::GaplessSettings;
use crate::toast::{ToastKind, Toaster};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct AudioMode {
    is_gapless: bool,
    is_exclusive: bool,
    is_bit_perfect: bool,
    is_normalizing: bool,
}

impl AudioMode {
    pub(super) fn from_settings(settings: &Settings) -> Self {
        Self {
            is_gapless: settings.gapless,
            is_exclusive: settings.exclusive_mode,
            is_bit_perfect: settings.bit_perfect,
            is_normalizing: settings.volume_normalization,
        }
    }

    fn gapless_settings(self) -> GaplessSettings {
        GaplessSettings {
            is_gapless: self.is_gapless,
            is_exclusive: self.is_exclusive,
            is_bit_perfect: self.is_bit_perfect,
        }
    }
}

impl AppSettings {
    pub fn set_volume_normalization(
        &mut self,
        is_enabled: bool,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.mode.is_bit_perfect || self.is_output_switching {
            return Err("normalization is disabled while bit-perfect output is on".into());
        }
        self.persist_then(
            move |settings| settings.volume_normalization = is_enabled,
            move |this, cx| this.change_mode(cx, |mode| mode.is_normalizing = is_enabled),
            cx,
        );
        Ok(())
    }

    pub fn set_gapless(&mut self, is_enabled: bool, cx: &mut Context<Self>) {
        self.persist_then(
            move |settings| settings.gapless = is_enabled,
            move |this, cx| this.change_mode(cx, |mode| mode.is_gapless = is_enabled),
            cx,
        );
    }

    pub fn set_exclusive_mode(&mut self, is_enabled: bool, cx: &mut Context<Self>) {
        if self.is_output_switching {
            return;
        }
        if !is_enabled && self.mode.is_bit_perfect {
            self.leave_bit_perfect(true, cx);
            return;
        }
        self.persist_then(
            move |settings| settings.exclusive_mode = is_enabled,
            move |this, cx| {
                this.change_mode(cx, |mode| mode.is_exclusive = is_enabled);
                if is_enabled {
                    this.select_default_device(cx);
                }
            },
            cx,
        );
    }

    pub fn set_exclusive_device(&mut self, device: &str, cx: &mut Context<Self>) {
        let device = device.to_string();
        let stored = device.clone();
        self.persist_then(
            move |settings| settings.exclusive_device = Some(stored),
            move |this, cx| {
                let is_exclusive = this.mode.is_exclusive;
                AppState::global(cx)
                    .audio_commands
                    .set_exclusive(is_exclusive, Some(device.clone()));
                this.device = Some(device);
            },
            cx,
        );
    }

    pub fn set_dac_pre_roll(&mut self, pre_roll_millis: u32, cx: &mut Context<Self>) {
        self.persist_then(
            move |settings| settings.dac_pre_roll_millis = pre_roll_millis,
            move |_, cx| {
                AppState::global(cx)
                    .audio_commands
                    .set_dac_pre_roll(pre_roll_millis)
            },
            cx,
        );
    }

    pub fn set_bit_perfect(&mut self, is_enabled: bool, cx: &mut Context<Self>) {
        if self.is_output_switching {
            return;
        }
        match (is_enabled, self.mode.is_bit_perfect) {
            (true, false) => self.enter_bit_perfect(cx),
            (false, true) => self.leave_bit_perfect(false, cx),
            _ => {}
        }
    }

    fn enter_bit_perfect(&mut self, cx: &mut Context<Self>) {
        self.is_output_switching = true;
        let volume = self.player.read(cx).volume();
        let previous = PreviousOutput {
            volume,
            is_normalizing: self.mode.is_normalizing,
        };
        previous.save(AppState::global(cx).collection.store());
        self.previous_output = Some(previous);
        let ramp = self.ramp_volume(volume, 1., cx);
        cx.spawn(async move |this, cx| {
            ramp.await;
            let save = this
                .update(cx, |this, _| {
                    this.save(|settings| {
                        settings.volume_normalization = false;
                        settings.exclusive_mode = true;
                        settings.bit_perfect = true;
                    })
                })
                .ok();
            let result = match save {
                Some(save) => save.await,
                None => return,
            };
            if let Err(message) = &result {
                log::error!("[settings] {message}");
                cx.update(|cx| Toaster::show("Settings were not saved", ToastKind::Error, cx));
            }
            this.update(cx, |this, cx| {
                this.is_output_switching = false;
                if result.is_err() {
                    PreviousOutput::clear(AppState::global(cx).collection.store());
                    let previous = this.previous_output.take();
                    let target = previous.map_or(volume, |previous| previous.volume);
                    this.ramp_volume(1., target, cx).detach();
                    return;
                }
                this.change_mode(cx, |mode| {
                    mode.is_normalizing = false;
                    mode.is_exclusive = true;
                    mode.is_bit_perfect = true;
                });
                this.select_default_device(cx);
            })
            .ok();
        })
        .detach();
    }

    fn leave_bit_perfect(&mut self, also_exclusive: bool, cx: &mut Context<Self>) {
        self.is_output_switching = true;
        self.persist_or_else(
            move |settings| {
                settings.bit_perfect = false;
                if also_exclusive {
                    settings.exclusive_mode = false;
                }
            },
            move |this, cx| {
                this.change_mode(cx, |mode| {
                    mode.is_bit_perfect = false;
                    if also_exclusive {
                        mode.is_exclusive = false;
                    }
                });
                this.restore_previous_output(cx);
            },
            |this, _| this.is_output_switching = false,
            cx,
        );
    }

    fn restore_previous_output(&mut self, cx: &mut Context<Self>) {
        let previous = self.previous_output.take();
        PreviousOutput::clear(AppState::global(cx).collection.store());
        let target = previous.map_or(self.stored_volume, |previous| previous.volume);
        let current = self.player.read(cx).volume();
        let ramp = self.ramp_volume(current, target, cx);
        cx.spawn(async move |this, cx| {
            ramp.await;
            this.update(cx, |this, cx| {
                this.is_output_switching = false;
                this.schedule_volume_save(cx);
                let Some(previous) = previous else {
                    return;
                };
                let is_normalizing = previous.is_normalizing;
                this.persist_then(
                    move |settings| settings.volume_normalization = is_normalizing,
                    move |this, cx| {
                        this.change_mode(cx, |mode| mode.is_normalizing = is_normalizing)
                    },
                    cx,
                );
            })
            .ok();
        })
        .detach();
    }

    fn change_mode(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut AudioMode)) {
        let before = self.mode;
        let mut mode = before;
        change(&mut mode);
        let audio = AppState::global(cx).audio_commands.clone();
        if mode.is_normalizing != before.is_normalizing {
            self.player.update(cx, |player, cx| {
                player.set_normalization(mode.is_normalizing, cx)
            });
        }
        if mode.is_gapless != before.is_gapless {
            audio.set_gapless(mode.is_gapless);
        }
        if before.is_bit_perfect && !mode.is_bit_perfect {
            audio.set_bit_perfect(false);
        }
        if mode.is_exclusive != before.is_exclusive {
            audio.set_exclusive(mode.is_exclusive, self.device.clone());
        }
        if mode.is_bit_perfect && !before.is_bit_perfect {
            audio.set_bit_perfect(true);
        }
        if mode.is_gapless != before.is_gapless
            || mode.is_exclusive != before.is_exclusive
            || mode.is_bit_perfect != before.is_bit_perfect
        {
            self.player.update(cx, |player, cx| {
                player.apply_gapless_settings(mode.gapless_settings(), cx)
            });
        }
        self.mode = mode;
    }
}
