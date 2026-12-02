use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use crate::clock_lock::{ClockLockGate, ClockLockProbe};

pub(crate) struct RateChangeGate {
    clock_gate: Option<ClockLockGate>,
    pre_roll_millis: Arc<AtomicU32>,
    pre_roll_frames: u64,
}

impl RateChangeGate {
    pub(crate) fn new(
        clock_probe: Option<Box<dyn ClockLockProbe>>,
        pre_roll_millis: Arc<AtomicU32>,
        sample_rate: u32,
    ) -> Self {
        let mut gate = Self {
            clock_gate: clock_probe.map(ClockLockGate::new),
            pre_roll_millis,
            pre_roll_frames: 0,
        };
        gate.arm(sample_rate);
        gate
    }

    pub(crate) fn arm(&mut self, sample_rate: u32) {
        match self.clock_gate.as_mut() {
            Some(clock_gate) => clock_gate.arm(),
            None => {
                let pre_roll_millis = u64::from(self.pre_roll_millis.load(Ordering::Relaxed));
                self.pre_roll_frames = pre_roll_millis * u64::from(sample_rate) / 1000;
            }
        }
    }

    pub(crate) fn clock_gate(&mut self) -> Option<&mut ClockLockGate> {
        self.clock_gate.as_mut()
    }

    pub(crate) fn cancel(&mut self) {
        if let Some(clock_gate) = self.clock_gate.as_mut() {
            clock_gate.cancel();
        }
        self.pre_roll_frames = 0;
    }

    pub(crate) fn write_pre_roll<E>(
        &mut self,
        chunk_frames: u64,
        mut write_zeros: impl FnMut(u64) -> Result<(), E>,
    ) -> Result<(), E> {
        if self.pre_roll_frames == 0 {
            return Ok(());
        }
        while self.pre_roll_frames > 0 {
            let frames = self.pre_roll_frames.min(chunk_frames.max(1));
            write_zeros(frames)?;
            self.pre_roll_frames -= frames;
        }
        log::info!("[alsa-writer] DAC pre-roll written");
        Ok(())
    }
}

#[cfg(test)]
mod tests;
