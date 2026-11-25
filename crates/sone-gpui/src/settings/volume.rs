use std::time::Duration;

use gpui_kit::*;

use super::AppSettings;

const SAVE_DELAY: Duration = Duration::from_millis(500);
const RAMP_STEPS: u32 = 12;
const RAMP_STEP_DELAY: Duration = Duration::from_millis(25);

impl AppSettings {
    pub(super) fn schedule_volume_save(&mut self, cx: &mut Context<Self>) {
        let player = self.player.read(cx);
        let volume = player.volume();
        if player.is_bit_perfect() || self.is_output_switching || volume == self.stored_volume {
            self.volume_task = None;
            return;
        }
        if self
            .volume_task
            .as_ref()
            .is_some_and(|(pending, _)| *pending == volume)
        {
            return;
        }
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            this.update(cx, |this, cx| this.save_volume(volume, cx))
                .ok();
        });
        self.volume_task = Some((volume, task));
    }

    fn save_volume(&mut self, volume: f32, cx: &mut Context<Self>) {
        self.volume_task = None;
        self.stored_volume = volume;
        self.persist_then(move |settings| settings.volume = volume, |_, _| {}, cx);
    }

    pub(super) fn flush_volume(&mut self, cx: &mut Context<Self>) -> Task<()> {
        let Some((volume, _)) = self.volume_task.take() else {
            return Task::ready(());
        };
        if self.player.read(cx).is_bit_perfect() || self.is_output_switching {
            return Task::ready(());
        }
        self.stored_volume = volume;
        let save = self.save(move |settings| settings.volume = volume);
        cx.background_executor().spawn(async move {
            if let Err(message) = save.await {
                log::error!("[settings] {message}");
            }
        })
    }

    pub(super) fn ramp_volume(&self, from: f32, to: f32, cx: &mut Context<Self>) -> Task<()> {
        let player = self.player.clone();
        cx.spawn(async move |_, cx| {
            if from == to {
                player.update(cx, |player, cx| player.set_volume(to, cx));
                return;
            }
            for step in 1..=RAMP_STEPS {
                let level = match step {
                    RAMP_STEPS => to,
                    _ => from + (to - from) * step as f32 / RAMP_STEPS as f32,
                };
                player.update(cx, |player, cx| player.set_volume(level, cx));
                if step < RAMP_STEPS {
                    cx.background_executor().timer(RAMP_STEP_DELAY).await;
                }
            }
        })
    }
}
