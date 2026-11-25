mod redaction;
#[cfg(test)]
mod tests;

use std::io::Write;
use std::path::{Path, PathBuf};

use flexi_logger::{
    detailed_format, Cleanup, Criterion, DeferredNow, Duplicate, FileSpec, Logger, LoggerHandle,
    Naming, Record, WriteMode,
};
use gpui_kit::{App, Global};

const DEFAULT_SPEC: &str = "info,zbus=warn";
const ROTATION_BYTES: u64 = 5_000_000;
const ROTATED_FILES: usize = 9;

#[derive(Clone)]
pub struct LogSettings {
    toggle_path: PathBuf,
    directory: PathBuf,
}

impl Global for LogSettings {}

impl LogSettings {
    pub fn new(config_dir: &Path) -> Self {
        Self {
            toggle_path: config_dir.join("logging.toggle"),
            directory: config_dir.join("logs"),
        }
    }

    pub fn init(self, cx: &mut App) {
        cx.set_global(self);
    }

    pub fn get(cx: &App) -> Option<Self> {
        cx.try_global::<Self>().cloned()
    }

    pub fn is_enabled(&self) -> bool {
        std::fs::read_to_string(&self.toggle_path).map_or(true, |text| text.trim() != "false")
    }

    pub fn set_enabled(&self, is_enabled: bool) -> std::io::Result<()> {
        if let Some(parent) = self.toggle_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&self.toggle_path, if is_enabled { "true" } else { "false" })
    }

    pub fn prepare_directory(&self) -> std::io::Result<&Path> {
        std::fs::create_dir_all(&self.directory)?;
        Ok(&self.directory)
    }

    pub fn start(&self) -> Option<LoggerHandle> {
        let base = Logger::try_with_env_or_str(DEFAULT_SPEC).ok()?;
        let to_file = self.is_enabled() && self.prepare_directory().is_ok();
        let start_result = match to_file {
            true => base
                .log_to_file(
                    FileSpec::default()
                        .directory(&self.directory)
                        .basename("sone"),
                )
                .duplicate_to_stderr(Duplicate::All)
                .rotate(
                    Criterion::Size(ROTATION_BYTES),
                    Naming::Numbers,
                    Cleanup::KeepLogFiles(ROTATED_FILES),
                )
                .format_for_files(format_redacted)
                .write_mode(WriteMode::BufferAndFlush)
                .start(),
            false => base
                .log_to_stderr()
                .write_mode(WriteMode::BufferAndFlush)
                .start(),
        };
        match start_result {
            Ok(handle) => Some(handle),
            Err(e) => {
                eprintln!("[sone-gpui] logger unavailable: {e}");
                None
            }
        }
    }
}

fn format_redacted(
    writer: &mut dyn Write,
    now: &mut DeferredNow,
    record: &Record,
) -> std::io::Result<()> {
    let mut line = Vec::new();
    detailed_format(&mut line, now, record)?;
    writer.write_all(redaction::redact_urls(&String::from_utf8_lossy(&line)).as_bytes())
}
