use std::fmt;

use sone_core::{ErrorKind, SoneError};
use sone_store::StoreError;

#[derive(Debug)]
pub enum CollectionError {
    Api(SoneError),
    Store(StoreError),
}

impl CollectionError {
    pub fn kind(&self) -> ErrorKind {
        match self {
            Self::Api(error) => error.kind(),
            Self::Store(_) => ErrorKind::Internal,
        }
    }
}

impl fmt::Display for CollectionError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Api(error) => f.write_str(&error.log_safe()),
            Self::Store(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for CollectionError {}

impl From<SoneError> for CollectionError {
    fn from(error: SoneError) -> Self {
        Self::Api(error)
    }
}

impl From<StoreError> for CollectionError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}
