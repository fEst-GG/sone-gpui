mod cover;
mod directory;
mod download;
mod error;
mod event;
mod file;
mod key_check;
mod library;
mod migration;
mod queue;
mod reader;
mod snapshot;
#[cfg(test)]
mod tests;

pub use cover::{make_cover_url, parse_cover_url, IMAGE_BASE_URL};
pub use error::OfflineError;
pub use event::{OfflineEvent, PauseReason};
pub use file::{EncryptedReader, FileIdentity};
pub use library::{FreeSpaceProbe, OfflineLibrary, OfflineOptions, OFFLINE_LIMIT_SECS};
pub use migration::prepare_directory;
pub use queue::DownloadQueue;
pub use reader::OfflineReader;
pub use snapshot::{OfflineSnapshot, TrackStatus};
