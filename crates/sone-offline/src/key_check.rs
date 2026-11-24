use std::sync::Mutex;

use serde_json::json;
use sone_core::crypto::Crypto;
use sone_store::LibraryStore;

use crate::OfflineError;

const PREFERENCE: &str = "offline-key-check";
const SAMPLE: &[u8] = b"sone offline files";

#[derive(Default)]
pub(crate) struct KeyCheck {
    is_matching: Mutex<Option<bool>>,
}

impl KeyCheck {
    pub(crate) fn verify(&self, crypto: &Crypto, store: &LibraryStore) -> Result<(), OfflineError> {
        let mut is_matching = self.is_matching.lock().unwrap_or_else(|e| e.into_inner());
        if is_matching.is_none() {
            *is_matching = Some(match store.preference(PREFERENCE)? {
                Some(value) => {
                    let sealed: Vec<u8> = serde_json::from_value(value).unwrap_or_default();
                    crypto.open(&sealed, SAMPLE).is_ok()
                }
                None => {
                    write_sample(crypto, store)?;
                    true
                }
            });
        }
        match *is_matching {
            Some(true) => Ok(()),
            _ => Err(OfflineError::WrongKey),
        }
    }

    pub(crate) fn reset(&self, crypto: &Crypto, store: &LibraryStore) -> Result<(), OfflineError> {
        let mut is_matching = self.is_matching.lock().unwrap_or_else(|e| e.into_inner());
        write_sample(crypto, store)?;
        *is_matching = Some(true);
        Ok(())
    }
}

fn write_sample(crypto: &Crypto, store: &LibraryStore) -> Result<(), OfflineError> {
    let sealed = crypto.seal(SAMPLE, SAMPLE)?;
    Ok(store.set_preference(PREFERENCE, &json!(sealed))?)
}
