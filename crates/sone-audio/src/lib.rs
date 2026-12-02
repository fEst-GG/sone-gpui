pub mod audio;
#[cfg(target_os = "linux")]
mod clock_lock;
mod close_flag;
#[cfg(target_os = "linux")]
mod device_reservation;
pub mod local_media;
pub mod pipeline_probe;
#[cfg(target_os = "linux")]
mod rate_change;
mod replay;
pub mod signal_path;
mod track_end;
pub mod video;

use serde::Serialize;

pub trait EventSink: Send + Sync {
    fn emit_json(&self, event: &str, payload: String);
}

impl dyn EventSink {
    pub fn emit<S: Serialize>(&self, event: &str, payload: S) -> serde_json::Result<()> {
        self.emit_json(event, serde_json::to_string(&payload)?);
        Ok(())
    }
}
