pub use async_trait::async_trait;
pub mod discord;
mod discord_ipc;
pub mod idle_inhibit;
pub mod lyrics;
pub mod mcp;
#[cfg(target_os = "linux")]
pub mod mpris;
pub mod overlay;
pub mod scrobble;
pub mod streaming_privileges;
pub mod tidal_report;
#[cfg(target_os = "linux")]
pub mod tray;
