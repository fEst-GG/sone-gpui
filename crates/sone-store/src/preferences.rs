use rusqlite::{params, OptionalExtension};
use serde_json::Value;

use crate::{LibraryStore, StoreError};

impl LibraryStore {
    pub fn preference(&self, key: &str) -> Result<Option<Value>, StoreError> {
        let text: Option<String> = self
            .lock()
            .query_row(
                "SELECT value FROM preferences WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?;
        Ok(text.and_then(|text| serde_json::from_str(&text).ok()))
    }

    pub fn set_preference(&self, key: &str, value: &Value) -> Result<(), StoreError> {
        self.lock().execute(
            "INSERT OR REPLACE INTO preferences (key, value) VALUES (?1, ?2)",
            params![key, value.to_string()],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::LibraryStore;

    #[test]
    fn a_preference_is_read_back_until_it_is_replaced() {
        let store = LibraryStore::open_in_memory().unwrap();
        assert_eq!(store.preference("recent").unwrap(), None);
        store.set_preference("recent", &json!(["a"])).unwrap();
        store.set_preference("recent", &json!(["b", "a"])).unwrap();

        assert_eq!(store.preference("recent").unwrap(), Some(json!(["b", "a"])));
    }
}
