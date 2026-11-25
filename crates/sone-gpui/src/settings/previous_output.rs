use serde::{Deserialize, Serialize};
use sone_store::LibraryStore;

const PREVIOUS_OUTPUT_KEY: &str = "bit_perfect_previous_output";

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct PreviousOutput {
    pub(super) volume: f32,
    pub(super) is_normalizing: bool,
}

impl PreviousOutput {
    pub(super) fn load(store: &LibraryStore) -> Option<Self> {
        let saved = store.preference(PREVIOUS_OUTPUT_KEY).ok().flatten()?;
        serde_json::from_value(saved)
            .inspect_err(|e| {
                log::warn!("[settings] the output before bit-perfect is unreadable: {e}")
            })
            .ok()
    }

    pub(super) fn save(self, store: &LibraryStore) {
        let result = serde_json::to_value(self)
            .map_err(|e| e.to_string())
            .and_then(|value| {
                store
                    .set_preference(PREVIOUS_OUTPUT_KEY, &value)
                    .map_err(|e| e.to_string())
            });
        if let Err(e) = result {
            log::warn!("[settings] the output before bit-perfect was not saved: {e}");
        }
    }

    pub(super) fn clear(store: &LibraryStore) {
        if let Err(e) = store.set_preference(PREVIOUS_OUTPUT_KEY, &serde_json::Value::Null) {
            log::warn!("[settings] the output before bit-perfect was not cleared: {e}");
        }
    }
}
