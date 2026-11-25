use std::fmt;

use sone_core::SoneError;
use sone_store::StoreError;
use sone_sync::CollectionError;

#[derive(Debug)]
pub enum OfflineError {
    Api(SoneError),
    Store(StoreError),
    Io(std::io::Error),
    Corrupted,
    Protected,
    Preview,
    UnsupportedMedia,
    MediaStatus(u16),
    NotImage,
    RateLimited { retry_secs: u64 },
    LowDiskSpace,
    SignedOut,
    WrongKey,
    Expired,
    NotDownloaded,
    Cancelled,
    Crashed,
}

impl fmt::Display for OfflineError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Api(error) => f.write_str(&error.log_safe()),
            Self::Store(error) => error.fmt(f),
            Self::Io(error) => error.fmt(f),
            Self::Corrupted => f.write_str("the offline file is damaged"),
            Self::Protected => f.write_str("TIDAL offers this track only with copy protection"),
            Self::Preview => f.write_str("only a preview of this track is offered"),
            Self::UnsupportedMedia => f.write_str("the format of this track is not supported"),
            Self::NotImage => f.write_str("the server did not send an image"),
            Self::MediaStatus(status) => write!(f, "the media server answered {status}"),
            Self::RateLimited { .. } => f.write_str("too many requests"),
            Self::LowDiskSpace => f.write_str("not enough disk space"),
            Self::SignedOut => f.write_str("the account of this file is not signed in"),
            Self::WrongKey => f.write_str("the offline files belong to another key"),
            Self::Expired => f.write_str("TIDAL was not reached for too long"),
            Self::NotDownloaded => f.write_str("the track is not downloaded"),
            Self::Cancelled => f.write_str("the download was cancelled"),
            Self::Crashed => f.write_str("the download failed unexpectedly"),
        }
    }
}

impl std::error::Error for OfflineError {}

impl From<SoneError> for OfflineError {
    fn from(error: SoneError) -> Self {
        Self::Api(error)
    }
}

impl From<StoreError> for OfflineError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<std::io::Error> for OfflineError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<CollectionError> for OfflineError {
    fn from(error: CollectionError) -> Self {
        match error {
            CollectionError::Api(error) => Self::Api(error),
            CollectionError::Store(error) => Self::Store(error),
        }
    }
}
