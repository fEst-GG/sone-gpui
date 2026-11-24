pub mod crypto;
pub mod error;
pub mod sub_status;

pub use error::{ErrorKind, SoneError};

use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
